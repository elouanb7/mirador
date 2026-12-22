import MiradorCore
import SwiftUI

// « Mode API » in Réglages › Clés API: which account pays for the sessions started in Mirador,
// and the models offered with an OpenRouter key.

/// OpenRouter's list as last asked, or why it did not come.
struct OpenRouterList {
    var choices: [OpenRouterChoice] = []
    var error: String?
}

/// « Compte par défaut »: the Claude subscription, or one of the keys saved. Said in words under
/// its title when a key pays: it is billed.
struct SessionAccountRow: View {
    /// The keys a session can be paid with.
    let keys: [ApiKeyView]
    let settings: SettingsView
    let onChange: (SettingsView) -> Void

    private static let subscription = "subscription"

    private var paying: ApiKeyView? { keys.first { $0.account == settings.sessionAccount } }

    private var options: [ChoiceOption] {
        [ChoiceOption(id: Self.subscription, title: tr("Abonnement Claude"))]
            + keys.map { ChoiceOption(id: $0.account, title: "API · \($0.name)") }
    }

    var body: some View {
        SettingsRow {
            SettingText(
                SettingsIndex.sessionAccount,
                subtitle: paying.map { tr("Les sessions lancées dans Mirador sont facturées au token par \($0.name).") })
            ChoiceMenu(
                title: SettingsIndex.sessionAccount.title, options: options,
                selection: paying?.account ?? Self.subscription, onChoose: choose
            ) { option in
                Image(systemName: Self.symbol(option.id))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink2)
            } label: { isOpen in
                ChoicePill(isOpen: isOpen) {
                    Image(systemName: Self.symbol(paying?.account ?? Self.subscription))
                        .foregroundStyle(Palette.ink2)
                        .accessibilityHidden(true)
                    Text(paying.map { "API · \($0.name)" } ?? tr("Abonnement Claude"))
                }
            }
            .fixedSize()
        }
        .settingsAnchor(.sessionAccount)
    }

    private static func symbol(_ account: String) -> String { account == subscription ? "person.crop.circle" : "key" }

    private func choose(_ account: String) {
        var next = settings
        next.sessionAccount = account == Self.subscription ? nil : account
        onChange(next)
    }
}

/// « Modèles d’OpenRouter »: those the model list offers with its key, one per line with
/// « Retirer », and « Ajouter un modèle », which opens OpenRouter's own list.
struct OpenRouterModelsRow: View {
    let settings: SettingsView
    let limit: Int
    let onLoad: () async -> OpenRouterList
    let onChange: (SettingsView) -> Void
    /// Previews only: the list already there.
    var previewList: OpenRouterList?

    @State private var isOpen = false
    /// nil until « Ajouter un modèle » asks for it.
    @State private var list: OpenRouterList?

    private var picked: [OpenRouterModelView] { settings.openrouterModels }
    private var isFull: Bool { picked.count >= limit }

    var body: some View {
        SettingsRow(alignment: .top) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(alignment: .top, spacing: Theme.Space.s3) {
                    SettingText(
                        SettingsIndex.openRouterModels,
                        subtitle: picked.isEmpty ? tr("Aucun modèle choisi : la clé ne lance encore rien.") : nil)
                    addButton
                        .padding(.top, 1)
                }
                if !picked.isEmpty {
                    VStack(alignment: .leading, spacing: 4) {
                        ForEach(picked, id: \.id, content: row)
                    }
                }
            }
        }
        .settingsAnchor(.openRouterModels)
    }

    private func row(_ model: OpenRouterModelView) -> some View {
        HStack(spacing: Theme.Space.s2) {
            Text(model.name)
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
                .layoutPriority(1)
            Text(model.id)
                .font(.system(size: 11, design: .monospaced))
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
                .truncationMode(.middle)
            Spacer(minLength: Theme.Space.s2)
            Button(tr("Retirer")) { keep(picked.filter { $0.id != model.id }) }
                .buttonStyle(.window(.quiet, size: .sm))
                .fixedSize()
                .accessibilityLabel(tr("Retirer \(model.name)"))
        }
    }

    private var addButton: some View {
        Button { isOpen.toggle() } label: {
            Label(tr("Ajouter un modèle"), systemImage: "plus")
        }
        .buttonStyle(.window(.secondary, size: .sm))
        .disabled(isFull)
        .help(isFull ? tr("\(limit) modèles au plus") : "")
        .fixedSize()
        .dropdown(isPresented: $isOpen) {
            OpenRouterModelList(list: list ?? previewList, picked: Set(picked.map(\.id))) { model in
                isOpen = false
                keep(picked + [model])
            }
        }
        .task(id: isOpen) {
            // Asked once while Réglages is open; again after a failure.
            guard isOpen, list == nil || list?.error != nil else { return }
            list = nil
            let answer = await onLoad()
            if !Task.isCancelled { list = answer }
        }
    }

    private func keep(_ models: [OpenRouterModelView]) {
        var next = settings
        next.openrouterModels = models
        onChange(next)
    }
}

/// OpenRouter's models, by maker, with their price; a field narrows them.
struct OpenRouterModelList: View {
    /// nil while it is asked for.
    let list: OpenRouterList?
    let picked: Set<String>
    let onPick: (OpenRouterModelView) -> Void

    private static let width: CGFloat = 400

    var body: some View {
        if let list, list.error == nil {
            ChoiceList(
                title: SettingsIndex.openRouterModels.title,
                options: list.choices.filter { !picked.contains($0.model.id) }.map {
                    ChoiceOption(id: $0.model.id, title: $0.model.name, detail: $0.priceLabel, section: $0.maker)
                },
                selection: nil, width: Self.width
            ) { id in
                if let choice = list.choices.first(where: { $0.model.id == id }) { onPick(choice.model) }
            } mark: { _ in
                EmptyView()
            }
        } else {
            HStack(spacing: Theme.Space.s2) {
                if let error = list?.error {
                    InlineError(text: error)
                } else {
                    BusyIndicator(size: 11)
                    Text(tr("Lecture de la liste d’OpenRouter…"))
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                }
            }
            .padding(.horizontal, 16)
            .frame(width: Self.width, alignment: .leading)
            .frame(minHeight: 42)
        }
    }
}

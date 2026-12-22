import MiradorCore
import SwiftUI

/// Where a new conversation works: in the project (the default, each time), or in a copy of its
/// own. Kept by draft; what it names is looked for in the project's repositories when shown.
struct ChatFolderChoice: Equatable {
    var isIsolated = false
    /// The repository and the branch picked by hand; nil: the first one, on its current branch.
    var repository: String?
    var base: String?
}

/// Where a new conversation works, from its project's menu.
struct ChatFolderPick: Equatable {
    /// The project's repositories; empty when it has none, nil while they are read.
    var sources: [CopySourceView]?
    var choice = ChatFolderChoice()
    /// What each repository's settings ask of its copies, once read.
    var settings: [String: CopySettingsView] = [:]
    /// Why the copy is there without the user asking (another session works in the project);
    /// nil once the user chose.
    var defaultReason: String?

    /// What the settings of the repository copied ask.
    var currentSettings: CopySettingsView? {
        source.flatMap { settings[$0.repository] }
    }

    /// The repository a copy would be made from.
    var source: CopySourceView? {
        sources?.first { $0.repository == choice.repository } ?? sources?.first
    }

    /// The branch it would start from; nil when the repository is on none and none is picked.
    var base: String? {
        guard let source else { return nil }
        return choice.base.flatMap { source.branches.contains($0) ? $0 : nil } ?? source.branch
    }

    /// The copy was asked for, and the project may have one.
    var isIsolated: Bool { choice.isIsolated && sources?.isEmpty != true }

    /// Nothing is missing to launch.
    var isReady: Bool { !isIsolated || base != nil }

    /// What the core needs to make the copy; nil in the project.
    var copy: CopyChoice? {
        guard isIsolated, let source, let base else { return nil }
        return CopyChoice(repository: source.repository, base: base)
    }
}

/// Under the field while a copy is asked for (from the project's menu, or by default when
/// another session works in the project): « Copie isolée de gdcom », the repository when the
/// project has several, the branch it starts from, and « Dans le projet » to go back; below, why
/// it is there, what its preparation does (« Réglage » opens the settings), and what the copy
/// leaves behind (files not committed).
struct ChatCopyLine: View {
    let pick: ChatFolderPick
    /// « gdcom ».
    let projectName: String
    let onChoose: (ChatFolderChoice) -> Void
    /// A repository's settings, the project's (false) or the user's own (true).
    var onOpenSettings: (String, Bool) -> Void = { _, _ in }

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 6) {
                Image(systemName: "arrow.triangle.branch")
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .accessibilityHidden(true)
                Text(tr("Copie isolée de \(projectName)"))
                    .font(.calloutText)
                    .foregroundStyle(Palette.ink2)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .layoutPriority(1)
                    .help(copyHelp)
                if let source = pick.source {
                    startMenus(source)
                } else if pick.sources == nil {
                    BusyIndicator(size: 10)
                }
                Spacer(minLength: 8)
                Button(tr("Dans le projet")) { change { $0.isIsolated = false } }
                    .buttonStyle(.window(.quiet, size: .sm))
                    .fixedSize()
                    .help(tr("La session travaille dans le dossier du projet."))
            }
            .settlesSmallText()
            .frame(minHeight: 24)
            if let reason = pick.defaultReason {
                Text(reason)
                    .font(.calloutText)
                    .foregroundStyle(Palette.ink3)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.leading, 17)
            }
            if let source = pick.source, let settings = pick.currentSettings {
                preparation(settings, repository: source.repository)
            }
            if let leftBehind = pick.source?.leftBehind {
                Text(leftBehind)
                    .font(.calloutText)
                    .foregroundStyle(Palette.ink2)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.leading, 17)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Dossier de la session"))
    }

    /// « Préparée par pnpm install », its detail on hover, and « Réglage ⌄ ».
    private func preparation(_ settings: CopySettingsView, repository: String) -> some View {
        HStack(spacing: 6) {
            Text(settings.error ?? settings.summary)
                .font(.calloutText)
                .foregroundStyle(settings.error == nil ? Palette.ink2 : Palette.danger)
                .lineLimit(settings.error == nil ? 1 : nil)
                .truncationMode(.tail)
                .fixedSize(horizontal: false, vertical: settings.error != nil)
                .help(settings.detail)
            menu(tr("Réglage"), help: tr("Préparation des copies de ce dépôt : fichiers recopiés, commandes, ports")) {
                Button(settings.hasProjectFile
                    ? tr("Ouvrir le réglage du projet")
                    : tr("Créer le réglage du projet (.mirador/config.toml)"))
                {
                    onOpenSettings(repository, false)
                }
                Button(settings.hasPersonalFile
                    ? tr("Ouvrir le réglage personnel")
                    : tr("Créer un réglage personnel, hors du dépôt"))
                {
                    onOpenSettings(repository, true)
                }
            }
        }
        .padding(.leading, 17)
    }

    private var copyHelp: String {
        pick.sources?.isEmpty == true
            ? tr("Ce projet n’est pas un dépôt git : une copie isolée part d’un dépôt.")
            : tr("La session travaille dans une copie du projet, sur sa propre branche : plusieurs sessions avancent en même temps sans toucher aux mêmes fichiers. Les copies se gèrent sur la page du workspace.")
    }

    /// The repository when the project has several, then the branch.
    @ViewBuilder
    private func startMenus(_ source: CopySourceView) -> some View {
        if let sources = pick.sources, sources.count > 1 {
            menu(source.name, help: tr("Dépôt à copier")) {
                ForEach(sources, id: \.repository) { other in
                    item(other.name, isOn: other.repository == source.repository) {
                        change { $0.repository = other.repository; $0.base = nil }
                    }
                }
            }
        }
        menu(
            pick.base.map { tr("depuis \($0)") } ?? tr("Choisir la branche"),
            help: tr("Branche de départ, où le travail revient avec « Intégrer »")
        ) {
            ForEach(source.branches, id: \.self) { branch in
                item(branch, isOn: branch == pick.base) {
                    change { $0.repository = source.repository; $0.base = branch }
                }
            }
        }
    }

    private func menu(_ title: String, help: String, @ViewBuilder items: () -> some View) -> some View {
        Menu(content: items) {
            HStack(spacing: 4) {
                Text(title)
                    .lineLimit(1)
                    .truncationMode(.middle)
                Image(systemName: "chevron.down")
                    .font(.system(size: 8, weight: .bold))
                    .accessibilityHidden(true)
            }
            .frame(maxWidth: 220)
            .fixedSize()
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(ChipButtonStyle(isOn: false))
        .fixedSize()
        .help(help)
        .accessibilityLabel("\(help) : \(title)")
    }

    private func item(_ title: String, isOn: Bool, action: @escaping () -> Void) -> some View {
        Toggle(title, isOn: Binding(get: { isOn }, set: { _ in action() }))
    }

    private func change(_ edit: (inout ChatFolderChoice) -> Void) {
        var choice = pick.choice
        edit(&choice)
        onChoose(choice)
    }
}

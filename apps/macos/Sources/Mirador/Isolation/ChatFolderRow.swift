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

/// « Dossier » under a new conversation's project.
struct ChatFolderPick: Equatable {
    /// The project's repositories; empty when it has none, nil while they are read.
    var sources: [CopySourceView]?
    var choice = ChatFolderChoice()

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

/// « Dossier : Dans le projet · Dans une copie isolée », then what the copy starts from.
struct ChatFolderRow: View {
    let pick: ChatFolderPick
    let onChoose: (ChatFolderChoice) -> Void

    @Environment(\.chatIsNarrow) private var isNarrow

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(alignment: .top, spacing: Theme.Space.s2) {
                Text(tr("Dossier"))
                    .font(.system(size: 12, weight: .medium))
                    .foregroundStyle(Palette.ink2)
                    .frame(minWidth: ChatLaunchPlaceRow.labelWidth, alignment: .leading)
                    .frame(height: 24)
                FlowLayout(spacing: 6, lineSpacing: 6) {
                    Button(tr("Dans le projet")) { change { $0.isIsolated = false } }
                        .buttonStyle(ChipButtonStyle(isOn: !pick.isIsolated))
                        .help(tr("La session travaille dans le dossier du projet."))
                    Button(tr("Dans une copie isolée")) { change { $0.isIsolated = true } }
                        .buttonStyle(ChipButtonStyle(isOn: pick.isIsolated))
                        .disabled(pick.sources?.isEmpty == true)
                        .opacity(pick.sources?.isEmpty == true ? 0.4 : 1)
                        .help(copyHelp)
                    if pick.isIsolated, let source = pick.source {
                        startMenus(source)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                if !isNarrow, pick.isIsolated { note }
            }
            if pick.isIsolated, let leftBehind = pick.source?.leftBehind {
                Text(leftBehind)
                    .font(.calloutText)
                    .foregroundStyle(Palette.ink2)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.leading, ChatLaunchPlaceRow.labelWidth + Theme.Space.s2)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Dossier de la session"))
    }

    private var copyHelp: String {
        pick.sources?.isEmpty == true
            ? tr("Ce projet n’est pas un dépôt git : une copie isolée part d’un dépôt.")
            : tr("La session travaille dans une copie du projet, sur sa propre branche : plusieurs sessions avancent en même temps sans toucher aux mêmes fichiers. Les copies se gèrent sur la page du workspace.")
    }

    private var note: some View {
        Text(tr("nouvelle branche"))
            .font(.calloutText)
            .foregroundStyle(Palette.ink3)
            .lineLimit(1)
            .fixedSize()
            .frame(height: 24)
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

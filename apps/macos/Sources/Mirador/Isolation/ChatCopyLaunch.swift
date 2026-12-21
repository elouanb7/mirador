import MiradorCore
import SwiftUI

/// A request launched in a copy whose project runs commands first (`setup`): it waits in the chat
/// while they run, then goes to its session or its editor. Kept in `LaunchedRequest`; the core
/// does the waiting (`launch_hosted_in_copy`, `launch_in_copy`).
struct LaunchedCopy: Equatable {
    let made: CopyForTask
    let workspaceId: Int64
    let place: ChatLaunchPlace
    /// Picked in « Lancer »'s list; nil: the project's editor.
    let editor: EditorView?
    let choice: ChatSessionChoice
    /// The draft as it was written, given back when the copy is dropped.
    let text: String
    let attachments: [ChatAttachment]?
    let folderChoice: ChatFolderChoice
    /// The Linear issue the task is about.
    var issue: LinearIssueTask?
    var preparation: CopyPreparationView?
    /// Why the request did not go: the preparation failed or stopped, or the launch after it.
    var failure: String?
    /// A button's action is under way.
    var isBusy = false
}

/// What the buttons of a copy being prepared do.
struct ChatCopyLaunchActions {
    /// « Annuler » while it is prepared, « Supprimer la copie » after: the copy goes, the
    /// request comes back to the field.
    var drop: () -> Void = {}
    var launchAnyway: () -> Void = {}
    var prepareAgain: () -> Void = {}
    var openLog: () -> Void = {}
}

/// Under the request while its copy is prepared: the command running and what it said last, and
/// « Annuler ». When it failed: why, « Préparer à nouveau », « Lancer quand même », « Journal »
/// and « Supprimer la copie ».
struct ChatCopyLaunchLine: View {
    let copy: LaunchedCopy
    let actions: ChatCopyLaunchActions

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            if let failure = copy.failure {
                Text(failure)
                    .font(.calloutText)
                    .foregroundStyle(Palette.danger)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
                FlowLayout(spacing: Theme.Space.s2) {
                    Button(tr("Préparer à nouveau"), action: actions.prepareAgain)
                        .buttonStyle(.window(.secondary, size: .sm))
                        .help(tr("Relancer la préparation de la copie, puis envoyer la demande"))
                    Button(tr("Lancer quand même"), action: actions.launchAnyway)
                        .buttonStyle(.window(.secondary, size: .sm))
                        .help(tr("Envoyer la demande dans la copie telle qu’elle est"))
                    if copy.preparation?.log != nil {
                        Button(tr("Journal"), action: actions.openLog)
                            .buttonStyle(.window(.quiet, size: .sm))
                            .help(tr("Ce que les commandes de préparation ont écrit"))
                    }
                    Button(tr("Supprimer la copie"), action: actions.drop)
                        .buttonStyle(.window(.deny, size: .sm))
                        .help(tr("Supprimer la copie ; la demande revient dans le champ"))
                }
                .disabled(copy.isBusy)
            } else {
                HStack(alignment: .center, spacing: Theme.Space.s2) {
                    BusyIndicator()
                    Text(preparing)
                        .font(.calloutText)
                        .foregroundStyle(Palette.ink2)
                        .lineLimit(1)
                        .truncationMode(.tail)
                    Spacer(minLength: Theme.Space.s2)
                    if copy.preparation?.log != nil {
                        Button(tr("Journal"), action: actions.openLog)
                            .buttonStyle(.window(.quiet, size: .sm))
                    }
                    Button(tr("Annuler"), action: actions.drop)
                        .buttonStyle(.window(.secondary, size: .sm))
                        .help(tr("Arrêter la préparation et supprimer la copie ; la demande revient dans le champ"))
                }
                if let line = copy.preparation?.lastLine, !line.isEmpty {
                    Text(line)
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(Palette.ink3)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .padding(.leading, 22)
                }
                Text(tr("La demande part dès que la copie est prête."))
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .padding(.leading, 22)
            }
        }
        .padding(.vertical, 6)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Préparation de la copie"))
    }

    private var preparing: String {
        guard let sentence = copy.preparation?.sentence, !sentence.isEmpty else {
            return tr("Préparation de la copie…")
        }
        return sentence
    }
}

extension LaunchedRequest {
    /// « pré-remplie dans Cursor », « copie en préparation ».
    var placeLabel: String {
        guard let copy else { return tr("pré-remplie dans \(editorName)") }
        return copy.failure == nil ? tr("copie en préparation") : tr("demande pas encore partie")
    }
}

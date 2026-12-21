import MiradorCore
import SwiftUI

/// A click that makes or prepares a copy, held while the user reads the project's commands
/// (core `copy_commands_to_confirm`): asked the first time, and again once they change.
struct PendingCopyCommands: Identifiable {
    let id = UUID()
    let commands: CopyCommandsView
    /// What the click was for: runs once the commands are confirmed.
    let then: () -> Void
}

/// « Lancer les commandes de ce projet ? » : the commands a file of the repository asks its
/// copies to run, before any runs them.
private struct CopyCommandsQuestion: ViewModifier {
    @Binding var pending: PendingCopyCommands?
    let model: (any IsolationModel)?
    /// Why the confirmation could not be remembered.
    let onFailure: (String) -> Void

    func body(content: Content) -> some View {
        content.alert(
            tr("Lancer les commandes de ce projet ?"),
            isPresented: Binding(get: { pending != nil }, set: { if !$0 { pending = nil } }),
            presenting: pending
        ) { asked in
            Button(tr("Lancer les commandes")) {
                pending = nil
                Task {
                    if let failure = await model?.confirmCopyCommands(asked.commands) {
                        onFailure(failure)
                    } else {
                        asked.then()
                    }
                }
            }
            Button(tr("Annuler"), role: .cancel) { pending = nil }
        } message: { asked in
            Text(asked.commands.sentence)
        }
    }
}

extension View {
    func copyCommandsQuestion(
        _ pending: Binding<PendingCopyCommands?>, model: (any IsolationModel)?, onFailure: @escaping (String) -> Void
    ) -> some View {
        modifier(CopyCommandsQuestion(pending: pending, model: model, onFailure: onFailure))
    }
}

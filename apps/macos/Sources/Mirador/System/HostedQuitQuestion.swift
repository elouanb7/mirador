import AppKit

/// « Quitter et arrêter les sessions » stops the sessions Mirador runs (« Sessions sans
/// éditeur »), and so does a plain quit or an update's relaunch for those no keeper holds (none
/// on macOS, normally). When some work or wait for the user, Mirador asks once first; their
/// conversation is kept either way, to take up again here or in the editor.
@MainActor
enum HostedQuitQuestion {
    /// The user said yes: the quit that follows (an update's relaunch) does not ask again.
    static var isAgreed = false

    /// True: go on. `count`: the sessions at work; `relaunch`: an update's words.
    static func ask(count: Int, relaunch: Bool) -> Bool {
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = count == 1
            ? tr("Une session travaille dans Mirador")
            : tr("\(count) sessions travaillent dans Mirador")
        alert.informativeText = relaunch
            ? tr("Claude Code y travaille ou attend une réponse. Relancer Mirador pour la mise à jour arrête ces sessions ; leur conversation est gardée et se reprend ensuite dans Mirador ou dans l’éditeur.")
            : tr("Claude Code y travaille ou attend une réponse. Quitter Mirador arrête ces sessions ; leur conversation est gardée et se reprend ensuite dans Mirador ou dans l’éditeur.")
        alert.addButton(withTitle: relaunch ? tr("Relancer quand même") : tr("Quitter quand même"))
        alert.addButton(withTitle: tr("Annuler"))
        NSApp.activate()
        let goesOn = alert.runModal() == .alertFirstButtonReturn
        if goesOn { isAgreed = true }
        return goesOn
    }
}

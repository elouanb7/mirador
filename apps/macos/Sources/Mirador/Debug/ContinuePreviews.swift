import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// « Continuer dans Mirador » (Chat/ChatPanel.swift): the button beside « Ouvrir dans
    /// Cursor » in the header of an editor's conversation, with Sessions sans éditeur on.
    @MainActor
    static func renderContinuePreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        let now = WindowSample.now
        let conversations = ChatSamples.conversations(now: now)
        guard let selected = conversations.first(where: { $0.inEditor }) else { return }
        for (name, isContinuing) in [("continue-chat", false), ("continue-chat-busy", true)] {
            let panel = ChatPanel(
                conversations: conversations,
                hasLoadedConversations: true,
                selection: .session(selected.sessionId),
                selected: selected,
                launched: nil,
                messages: Array(ChatSamples.messages(now: now).prefix(2)),
                isLoadingMessages: false,
                usage: ChatSamples.usage(now: now),
                modelLabel: "Opus 5.5 · effort très élevé",
                opensIn: "Cursor",
                launchEditor: "Cursor",
                now: now,
                composer: .followUp(isSending: false, outcome: nil),
                draft: .constant(""),
                focusRequest: 0,
                actions: ChatActions(),
                canContinueInMirador: true,
                isContinuing: isContinuing
            )
            try write("\(name)-\(suffix).png", scheme: scheme, to: directory) {
                ChatPreviewWindow(data: data, width: 1180, height: 820, panel: panel)
            }
        }
    }
}

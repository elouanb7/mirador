import AppKit
import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// The states' shapes (« En attente » as Mirador's symbol, at every size the app uses, at 2x
    /// and at 1x where the glint goes), and « Claude travaille » in the chat. The working line
    /// turns in Core Animation, which the renderer cannot draw: the previews show it at rest.
    @MainActor
    static func renderStatePreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        try write("window-states-\(suffix).png", scheme: scheme, to: directory) {
            StateSheet()
        }
        // A 1x screen: the glint of a 12 pt symbol would cover a pixel, so it goes.
        try write("window-states-1x-\(suffix).png", scheme: scheme, to: directory) {
            StateSheet()
                .environment(\.displayScale, 1)
        }

        // A running conversation, its last message sent 1 min 12 s ago.
        let now = WindowSample.now
        let conversations = ChatSamples.conversations(now: now)
        let running = conversations[1]
        let messages = ChatSamples.messages(now: now).prefix(7) + [
            ChatMessageView(id: "w1", role: .user, text: "Relance les tests de la barre latérale.", detail: nil, at: now - 72_000),
            {
                var tool = ChatMessageView(id: "w2", role: .tool, text: "Bash · swift build", detail: "swift build", at: now - 60_000)
                tool.toolName = "Bash"
                tool.toolTarget = "swift build"
                return tool
            }(),
        ]
        let panel = ChatPanel(
            conversations: conversations,
            hasLoadedConversations: true,
            selection: .session(running.sessionId),
            selected: running,
            launched: nil,
            messages: Array(messages),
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
            tools: ChatComposerTools(info: ChatToolSamples.info(newSession: false))
        )
        try write("window-chat-working-\(suffix).png", scheme: scheme, to: directory) {
            ChatPreviewWindow(data: data, width: 1180, height: 820, panel: panel)
        }
    }
}

/// Each state's shape and word at the sizes the app uses (badge 10, lists 11, 13), the old square
/// beside « En attente » for comparison, and the working line at rest.
private struct StateSheet: View {
    private let states: [(SessionState, String)] = [
        (.waiting, "En attente"), (.running, "En cours"), (.review, "À relire"), (.idle, "Au repos"), (.error, "Erreur"),
    ]

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s4) {
            HStack(alignment: .top, spacing: Theme.Space.s8) {
                ForEach([CGFloat(10), 11, 13], id: \.self) { size in
                    VStack(alignment: .leading, spacing: 10) {
                        Text("\(Int(size)) pt")
                            .font(.system(size: 11, weight: .medium))
                            .foregroundStyle(Palette.ink3)
                        ForEach(states, id: \.1) { state, word in
                            HStack(spacing: 6) {
                                StateGlyph(state: state, size: size)
                                Text(word)
                                    .font(.system(size: size + 1))
                                    .foregroundStyle(Palette.ink2)
                            }
                        }
                    }
                }
                VStack(alignment: .leading, spacing: 10) {
                    Text("Badges")
                        .font(.system(size: 11, weight: .medium))
                        .foregroundStyle(Palette.ink3)
                    StatusBadge(state: .waiting, label: "2 en attente")
                    StatusBadge(state: .running, label: "3 en cours")
                    Text("Avant")
                        .font(.system(size: 11, weight: .medium))
                        .foregroundStyle(Palette.ink3)
                        .padding(.top, 6)
                    HStack(spacing: 6) {
                        RoundedRectangle(cornerRadius: 2, style: .continuous)
                            .fill(Palette.signal)
                            .frame(width: 8, height: 8)
                            .frame(width: 12, height: 12)
                        Text("En attente")
                            .font(.system(size: 12))
                            .foregroundStyle(Palette.ink2)
                    }
                }
                VStack(alignment: .leading, spacing: 10) {
                    Text("Symbole")
                        .font(.system(size: 11, weight: .medium))
                        .foregroundStyle(Palette.ink3)
                    HStack(alignment: .bottom, spacing: Theme.Space.s3) {
                        ForEach([CGFloat(11), 12, 16, 24], id: \.self) { size in
                            MarkGlyph(size: size)
                        }
                    }
                }
            }
            VStack(alignment: .leading, spacing: 10) {
                Text("Claude travaille (à l’arrêt)")
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(Palette.ink3)
                ChatWorkingLine(text: "Claude travaille…", since: WindowSample.now - 72_000)
                ChatWorkingLine(text: "Claude travaille…", since: WindowSample.now - 3_000)
                ChatWorkingLine(text: "Claude travaille…", since: WindowSample.now - (85 * 60 + 9) * 1000)
                ChatWorkingLine(text: "Claude travaille…")
            }
        }
        .padding(Theme.Space.s6)
        .background(Palette.paper)
        .environment(\.chatStaticRendering, true)
        .environment(\.chatFixedNow, WindowSample.now)
    }
}

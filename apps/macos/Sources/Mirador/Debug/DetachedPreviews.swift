import AppKit
import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// The two windows that leave the main one and the notch, as they stand over a desktop: the
    /// detached conversation, and « Encoche détachée » open on what waits. Their
    /// behaviour is `WindowsCheck`'s, in real windows.
    @MainActor
    static func renderDetachedPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        let now = WindowSample.now
        let conversations = ChatSamples.conversations(now: now)
        let portal = conversations[0]
        let pending = data.snapshot.pending
        let tabs = conversations.prefix(2).map { conversation in
            ChatTabItem(
                id: UUID(), title: conversation.title, state: conversation.state,
                isSelected: conversation.sessionId == portal.sessionId)
        } + [ChatTabItem(id: UUID(), title: tr("Nouvelle conversation"))]
        let chat = ChatPanel(
            conversations: conversations,
            hasLoadedConversations: true,
            selection: .session(portal.sessionId),
            selected: portal,
            launched: nil,
            messages: ChatSamples.messages(now: now),
            isLoadingMessages: false,
            usage: ChatSamples.usage(now: now),
            tokens: data.snapshot.sessions.first?.tokens,
            opensIn: "Cursor",
            now: now,
            composer: .followUp(isSending: false, outcome: nil),
            draft: .constant(""),
            focusRequest: 0,
            actions: ChatActions(),
            tools: ChatComposerTools(info: ChatToolSamples.info(newSession: false)),
            window: ChatWindowStyle(isPinnedOnTop: true, isListShown: false, tabs: tabs)
        )
        let notch = NotchView(
            pendingLabel: data.snapshot.pendingLabel, requests: Array(pending.prefix(2)), runningCount: data.snapshot.runningCount,
            geometry: NotchGeometry(hardwareNotchWidth: 0, notchHeight: 0), isExpanded: true,
            sessions: data.snapshot.sessions, fixedNow: now, availableHeight: 900, isFloating: true, onAction: { _ in })
        try write("window-detached-\(suffix).png", scheme: scheme, to: directory, settles: true) {
            HStack(alignment: .top, spacing: 40) {
                DetachedReplica(size: CGSize(width: 440, height: 600)) { chat }
                notch
                    .fixedSize()
                    .environment(\.colorScheme, .dark)
                    .compositingGroup()
                    .shadow(color: .black.opacity(0.3), radius: 18, y: 8)
            }
            .padding(48)
            .background(Palette.desktop)
            .environment(\.chatStaticRendering, true)
            .environment(\.chatFixedNow, now)
        }
    }
}

/// A window whose header is the content's own: the three buttons, the rounded edge, the shadow.
private struct DetachedReplica<Content: View>: View {
    let size: CGSize
    @ViewBuilder let content: Content

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 16, style: .continuous)
        content
            .frame(width: size.width, height: size.height)
            .overlay(alignment: .topLeading) {
                HStack(spacing: 9) {
                    ForEach([Color(red: 1, green: 0.37, blue: 0.34), Color(red: 1, green: 0.74, blue: 0.18), Color(red: 0.16, green: 0.78, blue: 0.25)], id: \.self) {
                        Circle().fill($0).frame(width: 14, height: 14)
                    }
                }
                .padding(.leading, 10)
                .padding(.top, 10)
            }
            .clipShape(shape)
            .overlay { shape.strokeBorder(Palette.panelEdge, lineWidth: 1) }
            .compositingGroup()
            .shadow(color: .black.opacity(0.28), radius: 24, y: 12)
    }
}

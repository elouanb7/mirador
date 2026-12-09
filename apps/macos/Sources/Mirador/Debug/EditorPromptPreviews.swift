import AppKit
import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// A permission Claude Code shows in the editor (auto mode took it back from the hook): the
    /// card reads like a permission, says where it is given, and offers only « Ouvrir dans
    /// Cursor ». In the open notch and in the window, with the same card without its command
    /// (no call could be told), and a regular permission beside it to compare.
    @MainActor
    static func renderEditorPromptPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        try write("notch-editor-prompt-\(suffix).png", scheme: scheme, to: directory) {
            NotchView(
                pendingLabel: "3 demandes",
                requests: [WindowSample.editorPrompt, WindowSample.editorPromptUnknown, WindowSample.permission],
                runningCount: 2,
                geometry: NotchGeometry(hardwareNotchWidth: 185, notchHeight: 32),
                isExpanded: true,
                fixedNow: WindowSample.now,
                onAction: { _ in }
            )
            .fixedSize()
            .padding(.bottom, 60)
            .frame(width: 760, alignment: .top)
            .background(alignment: .top) {
                ZStack(alignment: .top) {
                    scheme == .dark ? Color(red: 0x0b / 255, green: 0x0b / 255, blue: 0x0d / 255) : Palette.desktop
                    Color.primary.opacity(0.07).frame(height: 32)
                }
            }
        }
        // A narrow notch: the words go above the button.
        try write("notch-editor-prompt-narrow-\(suffix).png", scheme: scheme, to: directory) {
            RequestCard(request: WindowSample.editorPrompt, now: WindowSample.now)
                .environment(\.colorScheme, .dark)
                .frame(width: 400)
                .padding(Theme.Space.s3)
                .background(Palette.notchBg)
        }
        try write("window-editor-prompt-\(suffix).png", scheme: scheme, to: directory) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                ForEach([WindowSample.editorPrompt, WindowSample.editorPromptUnknown, WindowSample.permission], id: \.id) { request in
                    WindowRequestCard(
                        request: request,
                        client: "Atelier Nord",
                        now: WindowSample.now,
                        onSelectWorkspace: {},
                        onAction: { _ in }
                    )
                }
            }
            .padding(Theme.Space.s8)
            .frame(width: 1100)
            .background(Palette.paper)
        }
    }
}

extension WindowSample {
    /// A subagent's command the auto mode took back: Claude Code shows it in Cursor, where it is
    /// given. The core found the call the hook had let go.
    static let editorPrompt = RequestView(
        id: 51,
        kind: .notice,
        label: "Portail client · Scope studio OIDC",
        workspaceId: 1,
        project: "Portail client",
        session: "Scope studio OIDC",
        sentence: "Claude veut lancer une commande.",
        detail: "cd apps/api && npm run migrate -- --env dev --to 014_studio_scope",
        questions: [],
        rules: [],
        fromSubagent: true,
        receivedAt: now - minute,
        opensIn: "Cursor",
        sessionId: "s1",
        tool: "Bash",
        callsign: workspaceCallsign(name: "Portail client", client: "Atelier Nord"),
        editorPrompt: "Autorisation à donner dans Cursor."
    )

    /// The same wait when no call could be told: Claude Code's own words, as before.
    static let editorPromptUnknown = RequestView(
        id: 52,
        kind: .notice,
        label: "Bornes interactives · Export USB",
        workspaceId: 2,
        project: "Bornes interactives",
        session: "Export USB",
        sentence: "Claude needs your permission to use Bash",
        detail: nil,
        questions: [],
        rules: [],
        fromSubagent: false,
        receivedAt: now - 3 * minute,
        opensIn: "Cursor",
        sessionId: "s2",
        callsign: workspaceCallsign(name: "Bornes interactives", client: "Atelier Nord"),
        editorPrompt: "Autorisation à donner dans Cursor."
    )
}

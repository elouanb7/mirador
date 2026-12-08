import AppKit
import MiradorCore
import SwiftUI

/// A workspace's page (« tour de contrôle »): its callsign and actions, its editor window live
/// beside its fiche (client, editor, folders, tags, today's tokens), what waits, its day
/// session by session, its sessions in a table, the state of the project read from its
/// `STATUS.md`, and its Linear team.
struct WorkspacePage: View {
    let workspace: WorkspaceView
    let requests: [RequestView]
    let sessions: [SessionView]
    /// Every workspace, to read the requests' labels.
    let workspaces: [WorkspaceView]
    /// Milliseconds since 1970, for « il y a 5 min ».
    let now: Int64
    let onRequest: (RequestView, RequestAction) -> Void
    let onOpenSession: (String) -> Void
    let onNewSession: () -> Void
    /// A session's row: its conversation in the chat (⌘K).
    var onOpenConversation: (String) -> Void = { _ in }
    /// « Ouvrir dans Cursor » : the whole workspace (its `.code-workspace`, else its first folder).
    var onOpenWorkspace: () -> Void = {}
    /// « Épingler » / « Désépingler » : first in the sidebar.
    var onTogglePin: () -> Void = {}
    /// « Masquer » : out of the lists; its sessions go to the workspace around it.
    var onHide: () -> Void = {}
    /// Its tags (the fiche and the « ··· » menu).
    var actions = WorkspaceActions()
    /// « Journée »: the core's timeline of its sessions today; no section without a row.
    var day: DayTimelineView?

    @State private var width: CGFloat = 1100
    @State private var pages = ListPages()

    /// Sessions a page of the table holds.
    private static let sessionsPerPage: UInt32 = 10

    var body: some View {
        WindowPage {
            header
        } content: {
            content
        }
    }

    /// The page without its scroll view, for the previews.
    var pageBody: some View {
        WindowPage {
            header
        } content: {
            content
        }
        .pageBody
    }

    // MARK: Header

    private var header: some View {
        HStack(alignment: .center, spacing: Theme.Space.s3) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
                    Text(workspace.name)
                        .font(.system(size: 17, weight: .semibold))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                    if workspace.pinned {
                        Image(systemName: "pin.fill")
                            .font(.system(size: 10))
                            .foregroundStyle(Palette.ink3)
                            .accessibilityLabel("Épinglé")
                    }
                }
                HStack(spacing: Theme.Space.s2) {
                    StateGlyph(state: workspace.state, size: 11)
                    Text(headerLine)
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
            }
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
            Spacer(minLength: Theme.Space.s3)
            Button(action: onNewSession) {
                Label("Nouvelle session", systemImage: "plus")
            }
            .buttonStyle(.window(.accent))
            .fixedSize()
            .help("La demande se saisit dans la barre du haut, puis s’ouvre dans \(workspace.launchEditorName), pré-remplie.")
            Button(action: onOpenWorkspace) {
                Text("Ouvrir dans \(workspace.editorName)")
            }
            .buttonStyle(.window(.secondary))
            .fixedSize()
            .help("Ouvre le workspace entier dans \(workspace.editorName).")
            moreMenu
        }
    }

    /// « En attente · Coopérative du Vallon »: its state, then its client.
    private var headerLine: String {
        [workspace.stateLabel, workspace.client].compactMap { $0?.isEmpty == false ? $0 : nil }.joined(separator: " · ")
    }

    /// « ··· » : pin, tags, hide.
    private var moreMenu: some View {
        Menu {
            Button(workspace.pinned ? "Désépingler" : "Épingler", systemImage: workspace.pinned ? "pin.slash" : "pin", action: onTogglePin)
            Menu("Tags", systemImage: "tag") {
                WorkspaceTagItems(workspace: workspace, actions: actions)
            }
            Divider()
            Button("Masquer", systemImage: "eye.slash", action: onHide)
        } label: {
            Image(systemName: "ellipsis")
                .font(.system(size: 13, weight: .semibold))
                .frame(width: 16)
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.window(.secondary))
        .fixedSize()
        .help("Épingler, ranger par tags, masquer")
        .accessibilityLabel("Plus d’actions")
    }

    // MARK: Content

    @ViewBuilder
    private var content: some View {
        VStack(alignment: .leading, spacing: 40) {
            windowsAndFiche

            if !requests.isEmpty {
                ControlSection(title: "En attente", count: requests.count) {
                    RequestGrid(
                        requests: requests,
                        workspaces: workspaces,
                        sessions: sessions,
                        now: now,
                        linksToWorkspace: false,
                        onRequest: onRequest,
                        onOpenWorkspace: { _ in }
                    )
                }
            }

            if let day, !day.rows.isEmpty {
                WorkspaceDaySection(day: day, onSelect: onOpenConversation)
            }

            sessionsSection

            projectStatusSection

            // Its Linear team and project, once a Linear key is saved (Linear/LinearSettings.swift).
            WorkspaceLinearSection(workspaceId: workspace.id)
        }
        .padding(.top, Theme.Space.s2)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
    }

    // MARK: Windows and fiche

    private var hasThumbnail: Bool {
        ThumbnailService.shared.isEnabled && ThumbnailService.shared.thumbnails[workspace.id] != nil
    }

    /// Its editor window live (when there is one) beside its fiche, or above it when narrow.
    @ViewBuilder
    private var windowsAndFiche: some View {
        if hasThumbnail && width >= 760 {
            HStack(alignment: .top, spacing: Theme.Space.s4) {
                CursorThumbnail(workspaceId: workspace.id, style: .page)
                    .frame(maxWidth: .infinity, alignment: .topLeading)
                fiche
                    .frame(width: max(300, width * 0.4))
            }
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Fenêtres et fiche du workspace")
        } else {
            VStack(alignment: .leading, spacing: Theme.Space.s4) {
                if hasThumbnail {
                    CursorThumbnail(workspaceId: workspace.id, style: .page)
                }
                fiche
                    .frame(maxWidth: 640, alignment: .leading)
            }
        }
    }

    /// Ruled boxes like a flight strip: callsign, client, editor, folders, tags, today's figures
    /// and sessions.
    private var fiche: some View {
        VStack(spacing: 0) {
            HStack(spacing: Theme.Space.s3) {
                CallsignText(workspace.callsign)
                    .foregroundStyle(Palette.ink2)
                    .padding(.horizontal, Theme.Space.s3)
                    .frame(maxHeight: .infinity)
                    .background { SunkenFill() }
                Text("Indicatif du workspace")
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                Spacer(minLength: 0)
            }
            .frame(height: 38)
            rule(horizontal: true)
            ficheRow {
                FicheCell(label: workspace.folders.count > 1 ? "Dossiers" : "Dossier") {
                    folders
                }
            } trailing: {
                FicheCell(label: "Tags") {
                    tags
                }
            }
            rule(horizontal: true)
            ficheRow {
                FicheCell(label: "Aujourd’hui") {
                    Text(todayFigures)
                        .font(.system(size: 12, design: .monospaced))
                }
            } trailing: {
                FicheCell(label: "Sessions") {
                    Text(openSessions)
                        .font(.system(size: 12))
                }
            }
            rule(horizontal: true)
            ficheRow {
                FicheCell(label: "Client") {
                    Text(workspace.client.flatMap { $0.isEmpty ? nil : $0 } ?? "—")
                        .font(.system(size: 12))
                }
            } trailing: {
                FicheCell(label: "Éditeur") {
                    Text(workspace.editorName)
                        .font(.system(size: 12))
                }
            }
        }
        .foregroundStyle(Palette.ink)
        .controlPanel()
    }

    private func ficheRow<Leading: View, Trailing: View>(
        @ViewBuilder leading: () -> Leading,
        @ViewBuilder trailing: () -> Trailing
    ) -> some View {
        HStack(spacing: 0) {
            leading()
            rule(horizontal: false)
            trailing()
        }
        .fixedSize(horizontal: false, vertical: true)
    }

    private func rule(horizontal: Bool) -> some View {
        Rectangle()
            .fill(Palette.line)
            .frame(width: horizontal ? nil : 1, height: horizontal ? 1 : nil)
    }

    /// Each folder's name in mono, the Finder at its right.
    @ViewBuilder
    private var folders: some View {
        if workspace.folders.isEmpty {
            Text("Aucun dossier enregistré.")
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
        } else {
            VStack(alignment: .leading, spacing: 2) {
                ForEach(workspace.folders, id: \.self) { folder in
                    HStack(spacing: 4) {
                        Text(URL(fileURLWithPath: folder).lastPathComponent)
                            .font(.system(size: 12, design: .monospaced))
                            .lineLimit(1)
                            .truncationMode(.middle)
                            .help(folder)
                        Button {
                            NSWorkspace.shared.activateFileViewerSelecting([WindowWords.folderURL(folder)])
                        } label: {
                            Image(systemName: "folder")
                                .font(.system(size: 10))
                                .foregroundStyle(Palette.ink3)
                        }
                        .buttonStyle(.plain)
                        .help("Afficher \(folder) dans le Finder")
                        .accessibilityLabel("Afficher dans le Finder")
                    }
                }
            }
        }
    }

    /// The tags, each with its « × », and the menu that adds one.
    private var tags: some View {
        HStack(spacing: 6) {
            if !workspace.tags.isEmpty {
                TagChips(tags: workspace.tags) { tag in
                    actions.setTags(workspace.id, workspace.tags.filter { !WorkspaceTags.same($0, tag) })
                }
            }
            Menu {
                WorkspaceTagItems(workspace: workspace, actions: actions)
            } label: {
                Image(systemName: "plus")
                    .font(.system(size: 10, weight: .semibold))
            }
            .menuStyle(.button)
            .menuIndicator(.hidden)
            .buttonStyle(.window(.quiet, size: .sm))
            .fixedSize()
            .help("Les tags rangent les workspaces par usage (Freelance, Perso…) et filtrent la vue d’ensemble et la barre latérale.")
            .accessibilityLabel(workspace.tags.isEmpty ? "Ajouter un tag" : "Tags")
        }
    }

    /// « 24 M · ≈ 41,00 $ », the core's figures of the day.
    private var todayFigures: String {
        guard let day, day.tokensLabel != nil else { return "—" }
        return "\(day.tokensShort) · \(day.costShort)"
    }

    /// « 2 ouvertes »: its sessions that run, wait, or have something to read.
    private var openSessions: String {
        let open = sessions.count { $0.state != .idle }
        switch open {
        case 0: return sessions.isEmpty ? "Aucune" : "Aucune ouverte"
        case 1: return "1 ouverte"
        default: return "\(open) ouvertes"
        }
    }

    // MARK: Sessions

    private var sessionsSection: some View {
        let page = pages.slice(sessions, list: "sessions", size: Self.sessionsPerPage)
        return ControlSection(title: "Sessions", count: sessions.isEmpty ? nil : sessions.count) {
            PageControl(slice: page.slice) { pages.show($0, of: "sessions") }
        } content: {
            if sessions.isEmpty {
                Text("Aucune session ces derniers jours. Une tâche se lance depuis la barre du haut.")
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink2)
                    .padding(Theme.Space.s4)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .controlPanel()
            } else {
                ControlTable(rows: page.items, rowHeight: 52, onSelect: { onOpenConversation($0.sessionId) }) { session in
                    sessionCells(session)
                }
                // Each row as tall as its content, whatever room the page leaves.
                .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private var showsWideColumns: Bool { width >= 980 }
    private var showsMediumColumns: Bool { width >= 760 }

    @ViewBuilder
    private func sessionCells(_ session: SessionView) -> some View {
        SessionStateCell(session: session)
        VStack(alignment: .leading, spacing: 2) {
            Text(sessionTitle(session))
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
            Text(timeAgo(nowMs: now, atMs: session.lastActivityAt))
                .font(.system(size: 11))
                .monospacedDigit()
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
        }
        .padding(.horizontal, Theme.Space.s4)
        .padding(.vertical, Theme.Space.s2)
        .frame(maxWidth: .infinity, alignment: .leading)
        if showsWideColumns {
            Text(session.summary ?? "")
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink2)
                .lineLimit(2)
                .padding(.horizontal, Theme.Space.s3)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        SessionTokensFigure(tokens: session.tokens)
            .frame(width: 80, alignment: .trailing)
        if showsMediumColumns {
            figure(session.tokens?.costShort ?? "—", width: 112)
            figure(session.elapsedLabel(now: now), width: 84)
        }
        Button { onOpenSession(session.sessionId) } label: {
            Text("Ouvrir dans \(session.opensIn)")
        }
        .buttonStyle(.window(.secondary, size: .sm))
        .fixedSize()
        .padding(.leading, Theme.Space.s2)
        .padding(.trailing, Theme.Space.s4)
    }

    private func figure(_ text: String, width: CGFloat) -> some View {
        Text(text)
            .font(.system(size: 12, design: .monospaced))
            .foregroundStyle(Palette.ink2)
            .lineLimit(1)
            .padding(.horizontal, Theme.Space.s3)
            .frame(width: width, alignment: .trailing)
    }

    /// The session's own title: the core's label without the workspace in front.
    private func sessionTitle(_ session: SessionView) -> String {
        let parts = WindowWords.split(label: session.label, knownNames: [workspace.name])
        return parts.session ?? session.label
    }

    // MARK: STATUS.md

    private var projectStatusSection: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
                Text("État du projet")
                    .font(.system(size: 15, weight: .medium))
                    .foregroundStyle(Palette.ink)
                    .accessibilityAddTraits(.isHeader)
                Text("STATUS.md")
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(Palette.ink3)
                Spacer(minLength: Theme.Space.s2)
                if let updatedAt = workspace.projectStatus?.updatedAt {
                    Text("Mis à jour \(timeAgo(nowMs: now, atMs: updatedAt))")
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                }
            }
            if let status = workspace.projectStatus {
                VStack(spacing: 0) {
                    HStack(alignment: .top, spacing: 0) {
                        statusCell("Fait récemment", status.done)
                        rule(horizontal: false)
                        statusCell("À valider", status.toValidate, isSignal: true)
                    }
                    .fixedSize(horizontal: false, vertical: true)
                    rule(horizontal: true)
                    HStack(alignment: .top, spacing: 0) {
                        statusCell("Prochaine étape", status.next)
                        rule(horizontal: false)
                        statusCell("Bloquants", status.blockers)
                    }
                    .fixedSize(horizontal: false, vertical: true)
                }
                .controlPanel()
            } else {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Pas de STATUS.md")
                        .font(.system(size: 13, weight: .medium))
                        .foregroundStyle(Palette.ink)
                    Text("Mirador le lit à la racine du premier dossier du workspace.")
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink2)
                }
                .padding(Theme.Space.s4)
                .frame(maxWidth: .infinity, alignment: .leading)
                .controlPanel()
            }
        }
    }

    private func statusCell(_ title: String, _ items: [String], isSignal: Bool = false) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            Text(title)
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(isSignal && !items.isEmpty ? Palette.signalText : Palette.ink2)
            if items.isEmpty {
                Text("Aucun élément.")
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink3)
            } else {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                        HStack(alignment: .firstTextBaseline, spacing: 6) {
                            Text("•")
                                .foregroundStyle(Palette.ink3)
                            Text(item)
                                .foregroundStyle(Palette.ink)
                                .fixedSize(horizontal: false, vertical: true)
                                .textSelection(.enabled)
                        }
                        .font(.system(size: 13))
                        .lineSpacing(2)
                    }
                }
            }
        }
        .padding(.vertical, Theme.Space.s4)
        .padding(.horizontal, 20)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }
}

/// A box of the fiche: its label in small quiet type, its value under it.
private struct FicheCell<Value: View>: View {
    let label: String
    @ViewBuilder var value: Value

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s1) {
            Text(label)
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
            value
        }
        .padding(.vertical, 10)
        .padding(.horizontal, Theme.Space.s3)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .accessibilityElement(children: .contain)
    }
}

/// The state column of a session's row: its shape and its word, on `signal-soft` when it
/// waits, sunken otherwise (the callsign column of « Vue d’ensemble »).
struct SessionStateCell: View {
    let session: SessionView
    var width: CGFloat = 124

    var body: some View {
        let isWaiting = session.state == .waiting
        HStack(spacing: Theme.Space.s2) {
            StateGlyph(state: session.state, size: 11)
            Text(session.stateLabel)
                .font(.system(size: 12))
                .foregroundStyle(isWaiting ? Palette.signalText : (session.state == .idle ? Palette.ink3 : Palette.ink2))
                .lineLimit(1)
        }
        .padding(.horizontal, Theme.Space.s3)
        .frame(width: width, alignment: .leading)
        .frame(maxHeight: .infinity)
        .background {
            if isWaiting { Palette.signalSoft } else { SunkenFill() }
        }
    }
}

/// A session's tokens in mono, its « équivalent API » detail on a click.
struct SessionTokensFigure: View {
    let tokens: SessionTokensView?
    @State private var isShowingCost = false

    var body: some View {
        if let tokens {
            Button { isShowingCost.toggle() } label: {
                Text(tokens.totalShort)
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .padding(.horizontal, Theme.Space.s3)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .pointerStyle(.link)
            .help([tokens.totalLabel, tokens.contextLabel].compactMap { $0 }.joined(separator: " · ") + ". Équivalent en coût d’API")
            .accessibilityLabel("\(tokens.totalLabel). Équivalent en coût d’API")
            .popover(isPresented: $isShowingCost, arrowEdge: .bottom) {
                TokenCostDetail(tokens: tokens)
            }
        } else {
            Text("—")
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(Palette.ink3)
                .padding(.horizontal, Theme.Space.s3)
        }
    }
}

extension SessionView {
    /// « 1 h 25 »: from its start to now while it works, to its last activity once it rests.
    func elapsedLabel(now: Int64) -> String {
        guard startedAt > 0 else { return "—" }
        let isLive = state == .running || state == .waiting
        let end = isLive ? max(now, lastActivityAt) : lastActivityAt
        return durationLabel(ms: end - startedAt)
    }
}

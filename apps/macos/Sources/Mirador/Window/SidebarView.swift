import AppKit
import MiradorCore
import SwiftUI

/// The sidebar (source list, system glass): « Vue d’ensemble » at the top with its sections
/// (« En attente », « Sessions »), the pinned workspaces, then the others, each with the shape
/// of its state (right click: pin, open, hide), « Non classé » after them, « Réglages » at the
/// foot. The signal counter appears only when something waits.
struct SidebarView: View {
    @Binding var selection: WindowDestination?
    let workspaces: [WorkspaceView]
    let pendingCount: Int
    /// Linear issues to launch (Linear/), shown next to « Linear ».
    var linearCount = 0
    var actions = WorkspaceActions()
    /// « Forfait Claude » at the foot; nil when the core has no reading.
    var usage: UsageView?
    /// The sessions of « Vue d’ensemble » (its « Sessions » row).
    var sessionCount = 0
    /// The sessions no workspace covers (« Non classé »).
    var unsortedCount = 0
    /// Réglages › « Masquer les workspaces au repos »: the pinned one and the open one stay.
    var hidesIdle = false
    /// Opens « Vue d’ensemble » at one of its sections.
    var onJump: (OverviewAnchor) -> Void = { _ in }
    /// A new version, downloaded or found: shown above « Forfait Claude ».
    var updater: AppUpdater = .shared

    /// Shared with the overview's filter.
    @AppStorage(WorkspaceTagFilter.key) private var tagFilter = ""

    /// The workspaces of the chosen tag, and every one that waits for an answer; without the
    /// ones at rest when Réglages says so (except pinned and open).
    private var shown: [WorkspaceView] {
        workspaces.filter { workspace in
            if workspace.state == .waiting { return true }
            if hidesIdle, workspace.state == .idle, !workspace.pinned,
               selection != .workspace(workspace.id) {
                return false
            }
            return WorkspaceTagFilter.matches(workspace, tagFilter)
        }
    }

    private var tags: [String] {
        WorkspaceTags.merged(workspaces.flatMap(\.tags))
    }

    var body: some View {
        // The list and « Réglages » are stacked, not overlaid: a `safeAreaInset` on a sidebar
        // List lets the rows scroll under the button on macOS 26.
        VStack(spacing: 0) {
            List(selection: $selection) {
                Section {
                    SidebarOverviewRow()
                        .tag(WindowDestination.overview)
                    SidebarAnchorRows(pendingCount: pendingCount, sessionCount: sessionCount, onJump: onJump)
                    SidebarActivityRow()
                        .tag(WindowDestination.activity)
                    SidebarLinearRow(count: linearCount)
                        .tag(WindowDestination.linear)
                }
                let shared = Self.sharedNames(workspaces)
                let pinned = Self.ordered(shown.filter(\.pinned))
                if !pinned.isEmpty {
                    Section(tr("Épinglés")) {
                        ForEach(pinned, id: \.id) { workspace in
                            row(workspace, showsClient: shared.contains(workspace.name))
                        }
                    }
                }
                Section {
                    ForEach(Self.ordered(shown.filter { !$0.pinned }), id: \.id) { workspace in
                        row(workspace, showsClient: shared.contains(workspace.name))
                    }
                    if unsortedCount > 0 {
                        SidebarUnsortedRow(count: unsortedCount) { onJump(.unsorted) }
                    }
                } header: {
                    workspacesHeader
                }
            }
            .listStyle(.sidebar)

            if updater.ready != nil || updater.available != nil {
                UpdateNotice(updater: updater)
                    .padding(.horizontal, 10)
                    .padding(.bottom, Theme.Space.s2)
            }

            if let usage, !usage.windows.isEmpty {
                PlanUsageFooter(usage: usage)
                    .padding(.horizontal, 10)
            }

            SidebarSettingsButton(isSelected: selection == .settings) {
                selection = .settings
            }
            .padding(.horizontal, 10)
            .padding(.top, 6)
            .padding(.bottom, 10)
        }
    }

    /// « Workspaces », and the tag filter when tags exist: « Workspaces · Freelance ».
    @ViewBuilder
    private var workspacesHeader: some View {
        if tags.isEmpty && tagFilter.isEmpty {
            Text(tr("Workspaces"))
        } else {
            HStack(spacing: 4) {
                Menu {
                    TagFilterMenuItems(tags: tags, filter: $tagFilter)
                } label: {
                    HStack(spacing: 3) {
                        Text(tagFilter.isEmpty ? tr("Workspaces") : tr("Workspaces · \(WorkspaceTagFilter.label(tagFilter))"))
                        Image(systemName: "chevron.down")
                            .font(.system(size: 8, weight: .bold))
                    }
                }
                .menuStyle(.button)
                .buttonStyle(.plain)
                .fixedSize()
                .help(tr("Filtrer par tag"))
                if !tagFilter.isEmpty {
                    Button {
                        tagFilter = ""
                    } label: {
                        Image(systemName: "xmark.circle.fill")
                    }
                    .buttonStyle(.plain)
                    .help(tr("Tous les workspaces"))
                    .accessibilityLabel(tr("Retirer le filtre"))
                }
            }
        }
    }

    private func row(_ workspace: WorkspaceView, showsClient: Bool) -> some View {
        SidebarWorkspaceRow(workspace: workspace, showsClient: showsClient)
            .tag(WindowDestination.workspace(workspace.id))
            .workspaceMenu(workspace, actions: actions)
    }

    /// One list in the core's sidebar order: by activity (waiting, running, review, error,
    /// idle), then by name.
    static func ordered(_ workspaces: [WorkspaceView]) -> [WorkspaceView] {
        workspaces.sorted { $0.sidebarRank < $1.sidebarRank }
    }

    /// Names worn by more than one workspace (two « frontend »): those rows add their client.
    static func sharedNames(_ workspaces: [WorkspaceView]) -> Set<String> {
        let counts = Dictionary(grouping: workspaces, by: \.name).mapValues(\.count)
        return Set(counts.filter { $0.value > 1 }.keys)
    }
}

/// What a workspace's context menu does, in the sidebar and on the overview's cards (no-ops in
/// the previews).
struct WorkspaceActions {
    var open: (Int64) -> Void = { _ in }
    var setPinned: (Int64, Bool) -> Void = { _, _ in }
    var hide: (Int64) -> Void = { _ in }
    /// Replaces the workspace's tags.
    var setTags: (Int64, [String]) -> Void = { _, _ in }
    /// Every tag in use, with its count: the tag menus and the tag picker.
    var tags: [TagView] = []
}

/// Épingler · Tags · Ouvrir dans Cursor · Masquer.
struct WorkspaceContextMenu: View {
    let workspace: WorkspaceView
    let actions: WorkspaceActions
    /// « Tags › Gérer les tags… » : the tag picker, on the row the menu came from.
    var onManageTags: () -> Void = {}

    var body: some View {
        Button(workspace.pinned ? tr("Désépingler") : tr("Épingler"), systemImage: workspace.pinned ? "pin.slash" : "pin") {
            actions.setPinned(workspace.id, !workspace.pinned)
        }
        Menu(tr("Tags"), systemImage: "tag") {
            WorkspaceTagItems(workspace: workspace, actions: actions, onManage: onManageTags)
        }
        Button(tr("Ouvrir dans \(workspace.editorName)"), systemImage: "arrow.up.forward.app") {
            actions.open(workspace.id)
        }
        Divider()
        Button(tr("Masquer"), systemImage: "eye.slash") {
            actions.hide(workspace.id)
        }
    }
}

struct SidebarOverviewRow: View {
    /// The signal count, for a sidebar without the « En attente » row.
    var pendingCount = 0

    var body: some View {
        HStack(spacing: Theme.Space.s2) {
            Label {
                Text(tr("Vue d’ensemble"))
            } icon: {
                // The charte's grid (`components/bundle.js`, « overview »).
                Image(systemName: "square.grid.2x2")
                    .foregroundStyle(Palette.ink2)
            }
            Spacer(minLength: 0)
            if pendingCount > 0 {
                SignalCount(count: pendingCount)
            }
        }
    }
}

struct SidebarWorkspaceRow: View {
    let workspace: WorkspaceView
    /// Adds the client after the name, for names shared by several workspaces.
    var showsClient = false

    private var client: String? {
        guard showsClient, let client = workspace.client?.trimmingCharacters(in: .whitespaces),
              !client.isEmpty else { return nil }
        return client
    }

    var body: some View {
        HStack(spacing: Theme.Space.s2) {
            Label {
                HStack(spacing: 5) {
                    Text(workspace.name)
                    if let client {
                        Text(client).foregroundStyle(Palette.ink3)
                    }
                }
                .lineLimit(1)
                .truncationMode(.tail)
            } icon: {
                StateGlyph(state: workspace.state, size: 11)
                    .frame(width: 16)
            }
            Spacer(minLength: 0)
            if workspace.waitingCount > 0 {
                SignalCount(count: Int(workspace.waitingCount))
            }
        }
        .help([workspace.name, client, workspace.stateLabel].compactMap { $0 }.joined(separator: " · "))
        .accessibilityElement(children: .combine)
        .accessibilityLabel([workspace.name, client, workspace.stateLabel].compactMap { $0 }.joined(separator: ", "))
    }
}

/// « Activité », under « Sessions »: the week or the month of Claude Code, a page of its own.
struct SidebarActivityRow: View {
    var body: some View {
        HStack(spacing: Theme.Space.s2) {
            Label {
                Text(tr("Activité"))
            } icon: {
                Image(systemName: "chart.bar")
                    .foregroundStyle(Palette.ink2)
            }
            Spacer(minLength: 0)
        }
    }
}

/// « En attente » and « Sessions » under « Vue d’ensemble »: rows that open the page at that
/// section, not pages of their own (« Vue d’ensemble » stays selected). « En attente » only when
/// something waits.
struct SidebarAnchorRows: View {
    let pendingCount: Int
    let sessionCount: Int
    let onJump: (OverviewAnchor) -> Void

    /// Charter: with ink buttons, the signal count is ink too.
    private static var signalInk: Color { ThemeState.shared.inkButtons ? Palette.ink : Palette.signalText }

    var body: some View {
        if pendingCount > 0 {
            SidebarAnchorRow(title: tr("En attente"), count: pendingCount, countInk: Self.signalInk, action: { onJump(.pending) }) {
                Image(systemName: "tray")
                    .foregroundStyle(Palette.ink2)
            }
            .accessibilityLabel(tr(pendingCount, one: "En attente, \(pendingCount) demande", other: "En attente, \(pendingCount) demandes"))
        }
        if sessionCount > 0 {
            SidebarAnchorRow(title: tr("Sessions"), count: sessionCount, action: { onJump(.sessions) }) {
                Image(systemName: "terminal")
                    .foregroundStyle(Palette.ink2)
            }
            .accessibilityLabel(tr(sessionCount, one: "Sessions, \(sessionCount) session", other: "Sessions, \(sessionCount) sessions"))
        }
    }
}

/// « Non classé » after the workspaces: the sessions no workspace covers, on « Vue d’ensemble ».
struct SidebarUnsortedRow: View {
    let count: Int
    let action: () -> Void

    var body: some View {
        SidebarAnchorRow(title: tr("Non classé"), count: count, ink: Palette.ink2, action: action) {
            StateGlyph(state: .idle, size: 11)
                .frame(width: 16)
        }
        .help(tr("Les sessions qu’aucun workspace ne couvre"))
        .accessibilityLabel(tr(count, one: "Non classé, \(count) session", other: "Non classé, \(count) sessions"))
    }
}

/// A row of the sidebar that scrolls « Vue d’ensemble » to a section: drawn like the other rows,
/// its count in mono at the right.
struct SidebarAnchorRow<Icon: View>: View {
    let title: String
    let count: Int
    var countInk: Color = Palette.ink3
    var ink: Color = Palette.ink
    let action: () -> Void
    @ViewBuilder var icon: Icon

    var body: some View {
        Button(action: action) {
            HStack(spacing: Theme.Space.s2) {
                Label {
                    Text(title)
                        .foregroundStyle(ink)
                } icon: {
                    icon
                }
                Spacer(minLength: 0)
                Text("\(count)")
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(countInk)
                    .fixedSize()
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
    }
}

/// « Réglages » at the foot of the sidebar, drawn like a row of the list.
struct SidebarSettingsButton: View {
    let isSelected: Bool
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            Label {
                Text(tr("Réglages"))
                    .font(.system(size: 13, weight: isSelected ? .medium : .regular))
                    .foregroundStyle(Palette.ink)
            } icon: {
                Image(systemName: "gearshape")
                    .foregroundStyle(Palette.ink2)
            }
            .padding(.horizontal, 8)
            .frame(maxWidth: .infinity, minHeight: Theme.Size.controlMd, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
                    .fill(isSelected ? Palette.controlFillHover : (isHovered ? Palette.hover : .clear))
            )
            .contentShape(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous))
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }
}

/// A new version at the foot of the sidebar, where it is seen: « Installer et relancer » once
/// downloaded (Sparkle installs it anyway when Mirador quits), « Voir » when only found.
struct UpdateNotice: View {
    let updater: AppUpdater

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
                Image(systemName: "arrow.down.circle.fill")
                    .foregroundStyle(Palette.run)
                Text(title)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(Palette.ink)
            }
            if updater.ready != nil {
                Text(tr("Téléchargé : il s’installera en quittant Mirador."))
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Button(updater.ready == nil ? tr("Voir…") : tr("Installer et relancer")) { updater.run() }
                .buttonStyle(.window(.accent, size: .sm))
                .fixedSize()
        }
        .padding(Theme.Space.s3)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
                .fill(Palette.card)
        )
        .overlay(
            RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
                .strokeBorder(Palette.panelEdge)
        )
        .accessibilityElement(children: .contain)
    }

    private var title: String {
        if let ready = updater.ready { return tr("Mirador \(ready) est prêt") }
        return tr("Mirador \(updater.available ?? updater.version) est disponible")
    }
}

/// « Forfait Claude » at the foot of the sidebar: each usage window of the plan, its share, a
/// thin bar and when it resets, in the core's words. A click opens the usage page on claude.ai.
struct PlanUsageFooter: View {
    let usage: UsageView

    @State private var isHovered = false

    var body: some View {
        Button { UsagePage.open(usage) } label: { content }
            .buttonStyle(.plain)
            .onHover { isHovered = $0 }
            .help(tr("Ouvrir l’usage sur claude.ai"))
            .accessibilityHint(tr("Ouvre l’usage sur claude.ai"))
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            Text(tr("Forfait Claude"))
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(Palette.ink3)
            ForEach(usage.windows, id: \.name) { window in
                VStack(alignment: .leading, spacing: 6) {
                    HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
                        Text(window.name)
                            .font(.system(size: 13))
                            .foregroundStyle(Palette.ink)
                        Spacer(minLength: 0)
                        if let percent = window.percentLabel {
                            Text(percent)
                                .font(.system(size: 12, design: .monospaced))
                                .foregroundStyle(Palette.ink)
                        }
                    }
                    if let used = window.usedPercent {
                        UsageBar(fraction: used / 100)
                    }
                    if let reset = window.resetLabel {
                        Text(reset)
                            .font(.system(size: 11))
                            .foregroundStyle(Palette.ink3)
                    }
                }
                .accessibilityElement(children: .combine)
            }
        }
        .padding(.horizontal, Theme.Space.s2)
        .padding(.vertical, Theme.Space.s2)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
                .fill(isHovered ? Palette.hover : .clear)
        )
        .contentShape(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous))
        .padding(.top, Theme.Space.s1)
        .overlay(alignment: .top) {
            Rectangle().fill(Palette.line).frame(height: 1)
        }
    }
}

/// The plan's usage page on claude.ai (the core's address), in the browser.
enum UsagePage {
    @MainActor
    static func open(_ usage: UsageView) {
        guard let url = URL(string: usage.pageUrl) else { return }
        NSWorkspace.shared.open(url)
    }
}

/// A 4-point track and its share in `ink-2` (also under the chat's conversations, and in
/// « Activité », where a week that reached the limit takes `signal`).
struct UsageBar: View {
    let fraction: Double
    var tint: Color = Palette.ink2

    var body: some View {
        Capsule()
            .fill(Palette.grid)
            .frame(height: 4)
            .overlay(alignment: .leading) {
                GeometryReader { proxy in
                    Capsule()
                        .fill(tint)
                        .frame(width: proxy.size.width * min(max(fraction, 0), 1))
                }
            }
            .accessibilityHidden(true)
    }
}

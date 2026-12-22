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
    /// The finished tasks not reviewed yet, shown next to « À relire ».
    var reviewCount = 0
    /// Linear issues to launch (Linear/), shown next to « Linear ».
    var linearCount = 0
    /// The « À valider » items not ticked yet, shown next to « Suivi ».
    var validationCount = 0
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
    /// The update notice over the foot of the list.
    @State private var noticeHeight: CGFloat = 0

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
                        .sidebarPage(.overview, selection: selection)
                    SidebarAnchorRows(pendingCount: pendingCount, sessionCount: sessionCount, onJump: onJump)
                    SidebarReviewRow(count: reviewCount)
                        .sidebarPage(.review, selection: selection)
                    SidebarWrapUpRow(count: validationCount)
                        .sidebarPage(.wrapUp, selection: selection)
                    SidebarActivityRow()
                        .sidebarPage(.activity, selection: selection)
                    SidebarLinearRow(count: linearCount)
                        .sidebarPage(.linear, selection: selection)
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
                if updater.showsNotice {
                    // Room under the last row: it can be scrolled above the notice.
                    Color.clear
                        .frame(height: noticeHeight)
                        .listRowSeparator(.hidden)
                        .selectionDisabled()
                        .accessibilityHidden(true)
                }
            }
            .listStyle(.sidebar)
            .background(OwnSelectionMark())
            // Over the list, never under it in the stack: a row more there, and the list takes the
            // height of all its rows, its top out of the window and out of reach.
            .overlay(alignment: .bottom) {
                if updater.showsNotice {
                    UpdateNotice(updater: updater)
                        .padding(.horizontal, 10)
                        .padding(.bottom, Theme.Space.s2)
                        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { noticeHeight = $0 }
                }
            }

            if let usage, !usage.windows.isEmpty {
                PlanUsageFooter(usage: usage)
                    .padding(.horizontal, 10)
            }

            SidebarFoot(isSettingsSelected: selection == .settings) {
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
            .sidebarPage(.workspace(workspace.id), selection: selection)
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

/// The open page's row: the grey of « Réglages » at the foot, whether the keyboard is in the
/// sidebar or not. The system's mark turns to the accent there, where the icon and the count no
/// longer read, and says nothing of use.
private struct SidebarPage: ViewModifier {
    let page: WindowDestination
    let isSelected: Bool

    func body(content: Content) -> some View {
        content
            .environment(\.isSidebarPageOpen, isSelected)
            .tag(page)
            .listRowBackground(
                RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
                    .fill(isSelected ? Palette.controlFillHover : .clear)
                    .padding(.horizontal, 10))
    }
}

extension EnvironmentValues {
    @Entry fileprivate var isSidebarPageOpen = false
}

/// A page's name on its row, a little heavier while the page is open. The weight goes on the text
/// itself: without its mark, the system would leave the name of the last page in bold.
struct SidebarPageName: View {
    let name: String
    @Environment(\.isSidebarPageOpen) private var isOpen

    var body: some View { Text(name).fontWeight(isOpen ? .medium : .regular) }
}

private extension View {
    func sidebarPage(_ page: WindowDestination, selection: WindowDestination?) -> some View {
        modifier(SidebarPage(page: page, isSelected: selection == page))
    }
}

/// Behind the sidebar's list: takes the system's mark off its selected row (`SidebarPage` draws
/// it). The row is still selected, for the arrows and VoiceOver.
private struct OwnSelectionMark: NSViewRepresentable {
    func makeNSView(context: Context) -> Finder { Finder() }
    func updateNSView(_ view: Finder, context: Context) { view.look() }

    final class Finder: NSView {
        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            look()
        }

        /// The list may come after this view.
        func look() {
            DispatchQueue.main.async { [weak self] in
                guard let self, window != nil else { return }
                var ancestor = superview
                while let view = ancestor {
                    if let table = Self.table(in: view) {
                        if table.selectionHighlightStyle != .none { table.selectionHighlightStyle = .none }
                        return
                    }
                    ancestor = view.superview
                }
            }
        }

        private static func table(in view: NSView) -> NSTableView? {
            if let table = view as? NSTableView { return table }
            for child in view.subviews {
                if let found = table(in: child) { return found }
            }
            return nil
        }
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
                SidebarPageName(name: tr("Vue d’ensemble"))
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
                    SidebarPageName(name: workspace.name)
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
                SidebarPageName(name: tr("Activité"))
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
struct SidebarFoot: View {
    let isSettingsSelected: Bool
    let openSettings: () -> Void

    var body: some View {
        HStack(spacing: 4) {
            SidebarSettingsButton(isSelected: isSettingsSelected, action: openSettings)
            DetachedNotchButton()
        }
    }
}

/// « Détacher l’encoche », where it is looked for: next to « Réglages ».
private struct DetachedNotchButton: View {
    @State private var isHovered = false

    var body: some View {
        let isOpen = NotchWindowSetting.shared.isOpen
        let label = isOpen ? tr("Rattacher l’encoche") : tr("Détacher l’encoche : les demandes dans une petite fenêtre au premier plan")
        Button { NotchWindowSetting.shared.isOpen.toggle() } label: {
            Image(systemName: isOpen ? "pip.exit" : "pip.enter")
                .font(.system(size: 13))
                .foregroundStyle(isOpen ? Palette.run : Palette.ink2)
                .frame(width: Theme.Size.controlMd, height: Theme.Size.controlMd)
                .background(
                    RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
                        .fill(isHovered ? Palette.hover : .clear))
                .contentShape(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous))
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(label)
        .accessibilityLabel(label)
        .accessibilityAddTraits(isOpen ? .isSelected : [])
    }
}

/// « Réglages », with a dot on its gear while a new version waits there: Mirador's (found,
/// downloading or downloaded), « Plus tard » or not, or an AI tool's.
struct SidebarSettingsButton: View {
    let isSelected: Bool
    let action: () -> Void
    var updater: AppUpdater = .shared

    @State private var isHovered = false

    var body: some View {
        let hasUpdate = updater.incoming != nil
        let waits = hasUpdate || ToolVersionsState.shared.isWaiting
        Button(action: action) {
            Label {
                Text(tr("Réglages"))
                    .font(.system(size: 13, weight: isSelected ? .medium : .regular))
                    .foregroundStyle(Palette.ink)
            } icon: {
                Image(systemName: "gearshape")
                    .foregroundStyle(Palette.ink2)
                    .overlay(alignment: .topTrailing) {
                        if waits { UpdateDot().offset(x: 3, y: -2) }
                    }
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
        .help(
            hasUpdate
                ? tr("Une mise à jour de Mirador attend dans Réglages")
                : waits ? tr("Une nouvelle version d’un outil d’IA attend dans Réglages › Outils d’IA") : ""
        )
        .accessibilityValue(waits ? tr("Une mise à jour attend") : "")
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }
}

/// The dot of a waiting update (« Réglages », its « Général » tab), in the « en cours » color:
/// the system's work, not a request (only those are orange).
struct UpdateDot: View {
    var body: some View {
        Circle()
            .fill(Palette.run)
            .frame(width: 7, height: 7)
            .accessibilityHidden(true)
    }
}

/// A new version over the foot of the sidebar's list, where it is seen: Mirador's icon, the
/// version and « Nouveautés » (its notes on GitHub), then « Installer et relancer » once found or
/// downloaded. Sparkle installs a downloaded one anyway when Mirador quits: the button's help
/// says so. While it downloads, a thin bar fills instead of the button. « Plus tard » (×) hides
/// the notice until a newer version; the dot on « Réglages » stays.
struct UpdateNotice: View {
    let updater: AppUpdater

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            HStack(alignment: .top, spacing: 10) {
                UpdateAppIcon(size: 32)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                    detail
                }
                .padding(.top, 1)
                Spacer(minLength: 0)
                UpdateNoticeClose { updater.postpone() }
            }
            action
        }
        .padding(Theme.Space.s3)
        .frame(maxWidth: .infinity, alignment: .leading)
        .windowOverlay(radius: Theme.Radius.lg)
        .background { ScrollsListBehind().accessibilityHidden(true) }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Mise à jour de Mirador"))
    }

    /// « Mirador 0.3.1 »; Mirador Dev: « Mirador Dev ».
    private var title: String {
        if DevBuild.isRunning { return "Mirador Dev" }
        return tr("Mirador \(updater.incoming ?? updater.version)")
    }

    /// Under the title: where the download stands, else « Nouveautés » (the version's notes);
    /// Mirador Dev: when the new build was made.
    @ViewBuilder private var detail: some View {
        if let state = stateText {
            Text(state)
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
                .monospacedDigit()
                .lineLimit(1)
        } else if DevBuild.isRunning {
            Text(tr("Construite à \(updater.offeredBuildTime ?? "")"))
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
        } else if let version = updater.incoming, let url = URL(string: releaseNotesUrl(version: version)) {
            Link(destination: url) {
                HStack(spacing: 3) {
                    Text(tr("Nouveautés"))
                    Image(systemName: "arrow.up.right")
                        .font(.system(size: 8, weight: .semibold))
                        .accessibilityHidden(true)
                }
                .font(.system(size: 11))
            }
            .buttonStyle(UpdateNoticeLinkStyle())
            .help(tr("Les notes de la version \(version), sur GitHub"))
        }
    }

    private var stateText: String? {
        switch updater.phase {
        case .downloading:
            tr("Téléchargement…")
        case .installing:
            tr("Installation…")
        default:
            nil
        }
    }

    /// The button, or the download's bar; nothing while it installs.
    @ViewBuilder private var action: some View {
        switch updater.phase {
        case .downloading(_, let progress):
            HStack(spacing: Theme.Space.s2) {
                UpdateBar(progress: progress)
                if let progress {
                    Text("\(Int((progress * 100).rounded())) %")
                        .font(.system(size: 11))
                        .foregroundStyle(Palette.ink3)
                        .monospacedDigit()
                        .accessibilityHidden(true)
                }
            }
        case .installing:
            EmptyView()
        default:
            Button { updater.run() } label: {
                Text(DevBuild.isRunning ? tr("Relancer") : tr("Installer et relancer"))
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.window(.accent, size: .sm))
            .help(helpText)
        }
    }

    private var helpText: String {
        if DevBuild.isRunning { return tr("Relance Mirador Dev sur la construction la plus récente") }
        if updater.ready != nil { return tr("Sans ce clic, elle s’installe en quittant Mirador") }
        return tr("La télécharge, l’installe et relance Mirador")
    }
}

/// Mirador's own icon, the running app's (Mirador Dev's for Mirador Dev), drawn once in sRGB.
struct UpdateAppIcon: View {
    let size: CGFloat

    var body: some View {
        Group {
            if let image = EditorIcons.standardIcon(NSApp.applicationIconImage, points: size + 6) {
                // An app icon keeps a transparent margin around its shape: a little larger, it
                // weighs as much as the text beside it.
                Image(nsImage: image)
                    .resizable()
                    .interpolation(.high)
                    .frame(width: size + 6, height: size + 6)
            } else {
                Mark(size: size, tone: .brand)
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// « Plus tard » : a small × at the notice's corner.
private struct UpdateNoticeClose: View {
    let action: () -> Void
    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            Image(systemName: "xmark")
                .font(.system(size: 9, weight: .semibold))
                .foregroundStyle(isHovered ? Palette.ink2 : Palette.ink3)
                .frame(width: 18, height: 18)
                .background(Circle().fill(isHovered ? Palette.hover : .clear))
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(tr("Plus tard : la mise à jour reste dans Réglages"))
        .accessibilityLabel(tr("Plus tard"))
    }
}

/// « Nouveautés » : quiet, the ink on hover, like the window's links.
private struct UpdateNoticeLinkStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        Hovering { isHovered in
            configuration.label
                .foregroundStyle(isHovered ? Palette.ink : Palette.ink2)
                .contentShape(Rectangle())
        }
    }

    private struct Hovering<Content: View>: View {
        @ViewBuilder let content: (Bool) -> Content
        @State private var isHovered = false

        var body: some View {
            content(isHovered).onHover { isHovered = $0 }
        }
    }
}

/// The download's share, a thin bar in the « en cours » color; a quarter of it while the size is
/// unknown (no endless animation in the window: see the charte).
private struct UpdateBar: View {
    let progress: Double?

    var body: some View {
        GeometryReader { proxy in
            ZStack(alignment: .leading) {
                Capsule().fill(Palette.ink3.opacity(0.25))
                Capsule()
                    .fill(Palette.run)
                    .frame(width: max(4, proxy.size.width * (progress ?? 0.25)))
                    .animation(.easeOut(duration: 0.2), value: progress)
            }
        }
        .frame(height: 4)
        .padding(.vertical, 2)
        .accessibilityElement()
        .accessibilityLabel(tr("Téléchargement"))
        .accessibilityValue(progress.map { "\(Int(($0 * 100).rounded())) %" } ?? "")
    }
}

/// Behind what floats on a list: the wheel and the trackpad over it scroll the list. It only
/// listens: a view laid over the notice to catch them would take its button's clicks.
private struct ScrollsListBehind: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView { Listener() }
    func updateNSView(_ view: NSView, context: Context) {}

    private final class Listener: NSView {
        private var monitor: Any?

        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        override func viewWillMove(toWindow newWindow: NSWindow?) {
            super.viewWillMove(toWindow: newWindow)
            if let monitor { NSEvent.removeMonitor(monitor) }
            monitor = newWindow == nil ? nil : NSEvent.addLocalMonitorForEvents(matching: .scrollWheel) { [weak self] event in
                MainActor.assumeIsolated { self?.handOn(event) ?? false } ? nil : event
            }
        }

        /// Whether the event was over the notice, and went to the list.
        private func handOn(_ event: NSEvent) -> Bool {
            guard let window, event.window === window,
                  bounds.contains(convert(event.locationInWindow, from: nil)),
                  let list = listBehind(event.locationInWindow)
            else { return false }
            list.scrollWheel(with: event)
            return true
        }

        /// The nearest table of the window under this point.
        private func listBehind(_ point: NSPoint) -> NSScrollView? {
            var ancestor = superview
            while let view = ancestor {
                if let list = Self.list(in: view, at: point) { return list }
                ancestor = view.superview
            }
            return nil
        }

        private static func list(in view: NSView, at point: NSPoint) -> NSScrollView? {
            if let scroll = view as? NSScrollView, scroll.documentView is NSTableView {
                return scroll.bounds.contains(scroll.convert(point, from: nil)) ? scroll : nil
            }
            for child in view.subviews {
                if let found = list(in: child, at: point) { return found }
            }
            return nil
        }
    }
}

/// The update button of Réglages and of the sidebar notice. « Installer et relancer » once a
/// version is found or downloaded; while Mirador looks, downloads or installs, a ring turns (or
/// fills with the download) and the button waits; otherwise « Rechercher une mise à jour ».
struct UpdateButton: View {
    let updater: AppUpdater

    var body: some View {
        Group {
            if let busy = busyLabel {
                Button {} label: {
                    HStack(spacing: Theme.Space.s2) {
                        UpdateRing(progress: progress)
                        Text(busy)
                            .monospacedDigit()
                    }
                }
                .buttonStyle(.window(.secondary, size: .sm))
                // Not greyed out: the ring and the share stay readable; a click does nothing.
                .allowsHitTesting(false)
                .accessibilityAddTraits(.updatesFrequently)
            } else if updater.incoming != nil {
                Button(DevBuild.isRunning ? tr("Relancer") : tr("Installer et relancer")) { updater.run() }
                    .buttonStyle(.window(.accent, size: .sm))
            } else {
                Button(tr("Rechercher une mise à jour")) { updater.run() }
                    .buttonStyle(.window(.secondary, size: .sm))
                    .disabled(!updater.canCheck)
            }
        }
        .fixedSize()
    }

    private var busyLabel: String? {
        switch updater.phase {
        case .checking:
            tr("Recherche…")
        case .downloading(_, let progress?):
            tr("Téléchargement… \(Int((progress * 100).rounded())) %")
        case .downloading:
            tr("Téléchargement…")
        case .installing:
            tr("Installation…")
        default:
            nil
        }
    }

    private var progress: Double? {
        if case .downloading(_, let progress) = updater.phase { return progress }
        return nil
    }
}

/// A small ring next to the busy button's text, in the « en cours » blue: filled up to `progress`,
/// or a quarter that turns when the share is unknown (still with « Réduire les animations »).
private struct UpdateRing: View {
    let progress: Double?

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack {
            Circle()
                .stroke(Palette.ink3.opacity(0.3), lineWidth: 1.5)
            if let progress {
                arc(to: max(0.04, progress), angle: .degrees(-90))
            } else if reduceMotion {
                arc(to: 0.25, angle: .degrees(-90))
            } else {
                TimelineView(.animation) { context in
                    let turn = context.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1)
                    arc(to: 0.25, angle: .degrees(turn * 360 - 90))
                }
            }
        }
        .frame(width: 10, height: 10)
        .accessibilityHidden(true)
    }

    private func arc(to end: Double, angle: Angle) -> some View {
        Circle()
            .trim(from: 0, to: end)
            .stroke(Palette.run, style: StrokeStyle(lineWidth: 1.5, lineCap: .round))
            .rotationEffect(angle)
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

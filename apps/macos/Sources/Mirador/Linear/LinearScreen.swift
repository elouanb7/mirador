import AppKit
import MiradorCore
import SwiftUI
import WebKit

/// The Linear page in the window: reads the model's Linear state and runs the clicks (a card
/// dropped elsewhere, another priority wait for Linear off the main thread). « Lancer avec
/// Claude » and « Nouvelle issue » go to the window; « Ajouter un workspace Linear » opens its
/// dialog over the page.
struct LinearScreen: View {
    /// nil: no core (the page says where the key goes).
    let model: (any LinearModel)?
    /// « Lancer avec Claude » (issue, workspace).
    var onLaunch: (String, Int64?) -> Void = { _, _ in }
    /// Shows a session: its conversation here, or its editor.
    var onOpenSession: (String) -> Void = { _ in }
    let onOpenSettings: () -> Void
    /// A sentence at the bottom of the window.
    let onToast: (WindowToast) -> Void

    @State private var fallbackLayout: LinearLayout = .board
    @State private var isAddingKey = false
    /// The Linear key's page, read when the dialog opens.
    @State private var keyInfo: ApiKeyView?
    @Environment(\.writeLinearIssue) private var writeIssue

    var body: some View {
        if let model {
            page(model, state: model.linear)
        } else {
            LinearPage(board: nil, layout: $fallbackLayout, workspaces: [], actions: LinearActions(openSettings: onOpenSettings)) {
                EmptyView()
            }
        }
    }

    private func page(_ model: any LinearModel, state: LinearState) -> some View {
        let actions = actions(model, state: state)
        return LinearPage(
            board: state.board,
            layout: Binding(get: { state.layout }, set: { state.layout = $0 }),
            workspaces: model.workspaces,
            picks: state.picks,
            shown: state.shown,
            opened: state.opened,
            actions: actions
        ) {
            LinearWebTab(
                page: state.webPage(),
                state: state,
                workspaces: model.workspaces,
                picks: state.picks,
                actions: actions,
                lookup: { await model.linearIssue(address: $0) }
            )
        }
        .sheet(isPresented: $isAddingKey) {
            LinearKeySheet(
                info: keyInfo,
                save: { await model.addLinearKey($0) },
                onDone: { message in
                    isAddingKey = false
                    onToast(WindowToast(message: message))
                },
                onCancel: { isAddingKey = false }
            )
            .task { keyInfo = await model.linearKeyInfo() }
        }
    }

    /// A change Linear may refuse (its sentence shows); the issue's panel follows.
    private func change(_ issue: LinearIssueView, with model: any LinearModel, _ change: @escaping () async -> String?) {
        Task {
            if let error = await change() { onToast(WindowToast(message: error, tone: .error)) }
            if model.linear.openedIds.contains(issue.id) { await model.readLinearDetail(issue.id) }
        }
    }

    private func actions(_ model: any LinearModel, state: LinearState) -> LinearActions {
        LinearActions(
            pick: { issueId, workspaceId in state.picks[issueId] = workspaceId },
            launch: { issue, workspaceId in onLaunch(issue.id, workspaceId) },
            openSession: onOpenSession,
            showInLinear: { url in
                guard let url = URL(string: url) else { return }
                state.layout = .web
                _ = state.webPage().load(url)
            },
            openInBrowser: { url in
                if let url = URL(string: url) { NSWorkspace.shared.open(url) }
            },
            refresh: { model.refreshLinear() },
            show: { model.showLinear($0) },
            loadMore: { model.loadMoreLinear($0) },
            open: { id in
                state.open(id, isWithin: state.openedIds.last.map { state.details[$0]?.names(id) == true } ?? false)
                Task { await model.readLinearDetail(id) }
            },
            openPrevious: { state.openPrevious() },
            closeDetail: { state.closeDetail() },
            hideColumn: { model.showLinear(state.shown.togglingColumn($0)) },
            move: { issue, column in
                change(issue, with: model) { await model.moveLinearIssue(issue.id, to: column) }
            },
            setPriority: { issue, id in
                change(issue, with: model) { await model.setLinearPriority(issue.id, to: id) }
            },
            assign: { issue, id in
                change(issue, with: model) { await model.assignLinearIssue(issue.id, to: id) }
            },
            newIssue: { writeIssue?(LinearNewIssueSeed()) },
            addKey: { isAddingKey = true },
            openSettings: onOpenSettings
        )
    }
}

/// Linear itself, in a web view signed in with the user's own Linear session (cahier des
/// charges, « Linear intégré »). On an issue's page, the core reads its identifier in the
/// address, and « Lancer avec Claude » floats over the page.
struct LinearWebTab: View {
    let page: WebPage
    /// Back, forward, reload, sign out.
    var state: LinearState?
    let workspaces: [WorkspaceView]
    let picks: [String: Int64]
    let actions: LinearActions
    /// The issue of a page, from its address (may read Linear).
    let lookup: (String) async -> LinearIssueView?

    @State private var issue: LinearIssueView?

    var body: some View {
        VStack(spacing: 0) {
            if let state {
                LinearWebBar(page: page, state: state)
                Rectangle().fill(Palette.line).frame(height: 0.5)
            }
            webView
        }
    }

    private var webView: some View {
        WebView(page)
            .webViewBackForwardNavigationGestures(.enabled)
            .overlay(alignment: .bottom) {
                if let issue {
                    LinearLaunchBar(
                        issue: issue,
                        workspaces: workspaces,
                        picked: picks[issue.id],
                        actions: actions
                    )
                    .padding(.bottom, 18)
                    .padding(.horizontal, Theme.Space.s6)
                    .transition(.opacity.combined(with: .move(edge: .bottom)))
                }
            }
            .animation(.easeOut(duration: 0.2), value: issue?.id)
            // Again when the address changes, and once a launch is over (the issue moved).
            .task(id: LookupKey(url: page.url, launches: state?.launches ?? 0)) {
                guard let address = page.url?.absoluteString,
                      let identifier = linearIssueIdentifier(url: address)
                else {
                    issue = nil
                    return
                }
                if issue?.identifier != identifier { issue = nil }
                let found = await lookup(address)
                guard !Task.isCancelled else { return }
                issue = found
            }
    }

    private struct LookupKey: Equatable {
        var url: URL?
        var launches: Int
    }
}

/// Above the embedded Linear: back, forward, reload, where the page is, and a way out of a
/// wrong sign-in (« Effacer la connexion »).
struct LinearWebBar: View {
    let page: WebPage
    let state: LinearState

    @State private var confirmsSignOut = false

    var body: some View {
        HStack(spacing: 6) {
            Button(action: state.goBack) {
                Image(systemName: "chevron.left")
            }
            .disabled(page.backForwardList.backList.isEmpty)
            .help(tr("Page précédente"))
            .accessibilityLabel(tr("Page précédente"))
            Button(action: state.goForward) {
                Image(systemName: "chevron.right")
            }
            .disabled(page.backForwardList.forwardList.isEmpty)
            .help(tr("Page suivante"))
            .accessibilityLabel(tr("Page suivante"))
            Button(action: state.reload) {
                Image(systemName: page.isLoading ? "xmark" : "arrow.clockwise")
            }
            .help(page.isLoading ? tr("Arrêter") : tr("Recharger"))
            .accessibilityLabel(page.isLoading ? tr("Arrêter") : tr("Recharger"))

            Text(address)
                .font(.calloutText)
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
                .truncationMode(.middle)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.leading, 4)

            Button {
                if let url = page.url { NSWorkspace.shared.open(url) }
            } label: {
                Label(tr("Ouvrir dans le navigateur"), systemImage: "safari")
            }
            .disabled(page.url == nil)
            .help(tr("Ouvre cette page dans le navigateur par défaut (une autre session Linear que celle de Mirador)."))
            Menu {
                Button(tr("Accueil de Linear"), systemImage: "house", action: state.goHome)
                Divider()
                Button(tr("Effacer la connexion…"), systemImage: "rectangle.portrait.and.arrow.right", role: .destructive) {
                    confirmsSignOut = true
                }
            } label: {
                Image(systemName: "ellipsis")
            }
            .menuStyle(.button)
            .menuIndicator(.hidden)
            .fixedSize()
            .help(tr("Plus"))
            .accessibilityLabel(tr("Plus"))
        }
        .buttonStyle(.window(.quiet, size: .sm))
        .padding(.horizontal, Theme.Space.s4)
        .padding(.vertical, 6)
        .alert(tr("Effacer la connexion à Linear ?"), isPresented: $confirmsSignOut) {
            Button(tr("Effacer"), role: .destructive) {
                Task { await state.signOut() }
            }
            Button(tr("Annuler"), role: .cancel) {}
        } message: {
            Text(tr("Mirador oublie la session Linear et le compte Google de sa vue intégrée, puis revient à la page de connexion. Les navigateurs ne sont pas touchés ; la clé API reste."))
        }
    }

    /// `linear.app/acme/issue/ACM-12`, without the scheme.
    private var address: String {
        guard let url = page.url else { return "" }
        let host = url.host() ?? ""
        let path = url.path()
        return path == "/" ? host : host + path
    }
}

/// The bar over an issue's page in the embedded Linear: its identifier and title, its
/// workspace, « Lancer avec Claude » (or where it stands).
struct LinearLaunchBar: View {
    let issue: LinearIssueView
    let workspaces: [WorkspaceView]
    var picked: Int64?
    var actions = LinearActions()

    var body: some View {
        HStack(spacing: Theme.Space.s3) {
            VStack(alignment: .leading, spacing: 1) {
                Text("\(issue.identifier) · \(issue.stateLabel)")
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(Palette.ink2)
                    .lineLimit(1)
                Text(issue.title)
                    .font(.bodyStrong)
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
            .frame(maxWidth: 360, alignment: .leading)
            // The workspace chip and « Lancer avec Claude ».
            LinearIssueAction(
                issue: issue,
                workspaces: workspaces,
                picked: picked,
                actions: actions
            )
            .fixedSize()
        }
        .padding(.vertical, 10)
        .padding(.leading, Theme.Space.s4)
        .padding(.trailing, Theme.Space.s3)
        .windowOverlay(radius: Theme.Radius.xl)
        .frame(maxWidth: 760)
    }
}

extension LinearIssueDetail {
    /// Its parent or one of its sub-issues.
    func names(_ id: String) -> Bool { parent?.id == id || children.contains { $0.id == id } }
}

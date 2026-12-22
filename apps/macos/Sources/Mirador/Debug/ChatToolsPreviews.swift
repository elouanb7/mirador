import AppKit
import MiradorCore
import SwiftUI

/// Fictional « Images et liens » and composer tools for the chat's previews, in the core's
/// words (chat_tools). They go with `ChatSamples`' conversation about the studio scope.
@MainActor
enum ChatToolSamples {
    static let minute = ChatSamples.minute

    /// The conversation's links and files, in the order sent.
    static func links(now: Int64) -> ConversationLinksView {
        func link(
            _ kind: ChatLinkKind, _ sender: ChatLinkSender, _ name: String, _ target: String,
            _ label: String, _ minutesAgo: Int64, _ time: String, _ message: String, fromEnd: UInt64
        ) -> ChatLinkView {
            ChatLinkView(
                kind: kind, sender: sender, name: name, target: target,
                open: kind == .image && sender == .user ? nil : target,
                label: label, senderLabel: sender == .user ? "Moi" : "Claude",
                at: now - minutesAgo * minute, time: time, messageId: message,
                messagesFromEnd: fromEnd, count: 1
            )
        }
        let items = [
            link(.image, .user, "capture-portail.png", "capture-portail.png", "Image", 29, "17:31", "m1", fromEnd: 10),
            link(.file, .user, "docs/scopes.md", "~/Code/atelier/portail/docs/scopes.md", "Mentionné", 29, "17:31", "m1", fromEnd: 10),
            link(.file, .claude, "config/oidc.ts", "~/Code/atelier/portail/config/oidc.ts", "Lu", 27, "17:33", "m3", fromEnd: 8),
            link(.link, .claude, "openid.net/specs/openid-connect-core-1_0", "https://openid.net/specs/openid-connect-core-1_0.html",
                 "Page lue", 26, "17:34", "m4", fromEnd: 7),
            link(.file, .claude, "config/oidc.ts", "~/Code/atelier/portail/config/oidc.ts", "Modifié · +2 −1", 25, "17:35", "m5", fromEnd: 6),
            link(.file, .claude, "migrations/014_studio_scope.sql", "~/Code/atelier/portail/migrations/014_studio_scope.sql",
                 "Créé", 23, "17:37", "m6", fromEnd: 5),
            link(.link, .claude, "github.com/atelier-nord/portail/pull/12", "https://github.com/atelier-nord/portail/pull/12",
                 "Lien", 21, "17:39", "m9", fromEnd: 2),
        ]
        return ConversationLinksView(
            items: items, total: UInt32(items.count),
            files: UInt32(items.filter { $0.kind != .link }.count),
            links: UInt32(items.filter { $0.kind == .link }.count),
            messageCount: 22, complete: true
        )
    }

    /// What a new session can run with a DeepSeek and an OpenRouter key saved.
    static let accountModels: [ChatModelOption] = {
        func models(_ named: [(String, String, String)], account: String, section: String, billed: Bool) -> [ChatModelOption] {
            named.map {
                ChatModelOption(alias: $0.0, label: $0.1, detail: $0.2, account: account, section: section, billed: billed)
            }
        }
        return models(
            [("opus", "Opus 5.5", "par défaut"), ("fable", "Fable 5.2", "le plus capable"),
             ("sonnet", "Sonnet 5.5", "plus rapide"), ("haiku", "Haiku 5.5", "le plus léger")],
            account: "subscription", section: "Abonnement Claude", billed: false)
            + models([("deepseek-flash[1m]", "DeepSeek Flash", ""), ("deepseek-v4-pro[1m]", "DeepSeek V4 Pro", "")],
                     account: "deepseek", section: "API · DeepSeek, facturé au token", billed: true)
            + models([("openai/gpt-6.3-astra", "GPT-6.3 Astra", ""), ("x-ai/grok-4.7", "Grok 4.7", "")],
                     account: "openrouter", section: "API · OpenRouter, facturé au token", billed: true)
    }()

    /// What the core says of a follow-up (or of a new session).
    static func info(newSession: Bool = false) -> ChatComposerInfo {
        ChatComposerInfo(
            models: [
                ChatModelOption(alias: "opus", label: "Opus 5.5", detail: "par défaut"),
                ChatModelOption(alias: "fable", label: "Fable 5.2", detail: "le plus capable"),
                ChatModelOption(alias: "sonnet", label: "Sonnet 5.5", detail: "plus rapide"),
                ChatModelOption(alias: "haiku", label: "Haiku 5.5", detail: "le plus léger"),
            ],
            efforts: [
                ChatEffortOption(level: "low", label: "Faible", rank: 1),
                ChatEffortOption(level: "medium", label: "Moyen", rank: 2),
                ChatEffortOption(level: "high", label: "Élevé", rank: 3),
                ChatEffortOption(level: "xhigh", label: "Très élevé", rank: 4),
                ChatEffortOption(level: "max", label: "Max", rank: 5),
            ],
            currentModel: newSession ? nil : "Opus 5.5",
            currentModelAlias: newSession ? nil : "opus",
            launchModels: accountModels,
            currentEffort: newSession ? nil : "xhigh",
            ultracode: false,
            modelAndEffort: !newSession,
            modelAndEffortHelp: newSession
                ? tr("L'extension ouvre une nouvelle conversation avec le modèle et l'effort par défaut. Ils se changent ici dès que la conversation est ouverte.")
                : tr("Pour cette conversation seulement, à partir du prochain message. Le réglage par défaut ne change pas."),
            launchModelAndEffortHelp: tr("Pour cette conversation seulement. Le réglage par défaut ne change pas."),
            attachments: true,
            attachmentsHelp: "Les fichiers hors du projet sont copiés dans .mirador/attachments, ignoré par git, puis cités avec @.",
            commandsHelp: "Les commandes qui ouvrent une fenêtre de l'extension se lancent dans l'éditeur.",
            folder: "~/Code/atelier/portail"
        )
    }

    /// `/re` in a follow-up: the matches, the dialog commands left to the editor.
    static let commands: [SlashCommandView] = [
        SlashCommandView(name: "/review", detail: "Relire les changements en cours", argumentHint: nil,
                         source: .builtIn, isSkill: false, unavailable: nil),
        SlashCommandView(name: "/security-review", detail: "Relire la sécurité des changements en cours", argumentHint: nil,
                         source: .builtIn, isSkill: false, unavailable: nil),
        SlashCommandView(name: "/release-notes", detail: "Rédiger les notes de version du portail", argumentHint: "<version>",
                         source: .project, isSkill: false, unavailable: nil),
        SlashCommandView(name: "/refacto-guide", detail: "Guide de refactorisation de l'équipe", argumentHint: nil,
                         source: .user, isSkill: true, unavailable: nil),
        SlashCommandView(name: "/resume", detail: "Reprendre une autre conversation", argumentHint: nil, source: .builtIn,
                         isSkill: false, unavailable: "Ouvre une fenêtre de l'extension : à lancer dans l'éditeur."),
    ]

    /// `@oid`: the project's files, best first.
    static let files: [WorkspaceFileView] = [
        WorkspaceFileView(path: "config/oidc.ts", name: "oidc.ts", dir: "config"),
        WorkspaceFileView(path: "config/oidc.test.ts", name: "oidc.test.ts", dir: "config"),
        WorkspaceFileView(path: "docs/oidc-studio.md", name: "oidc-studio.md", dir: "docs"),
        WorkspaceFileView(path: "src/middleware/oidc-session.ts", name: "oidc-session.ts", dir: "src/middleware"),
    ]

    /// A screenshot dropped on the field and a file picked with `@`.
    static let attachments: [ChatAttachment] = [
        ChatAttachment(kind: .image, path: "/nonexistent/capture-commandes.png", name: "capture-commandes.png"),
        ChatAttachment(kind: .mention, path: "src/routes/orders.ts", name: "src/routes/orders.ts"),
    ]
}

extension WindowPreviews {
    /// The ⌘K chat at the level of Claude Code (step 4): « Images et liens » open (all, then
    /// the links only), files going with a follow-up, the lists of `/` and `@`, the model and
    /// the effort as the session uses them.
    @MainActor
    static func renderChatToolsPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        let now = WindowSample.now
        let conversations = ChatSamples.conversations(now: now)
        let messages = ChatSamples.messages(now: now)
        let usage = ChatSamples.usage(now: now)
        let links = ChatToolSamples.links(now: now)
        let portal = conversations[0]

        func panel(
            draft: String,
            linksOpen: Bool = false,
            filter: ChatLinkFilter = .all,
            attachments: [ChatAttachment] = [],
            popup: ChatPopup? = nil,
            choice: ChatSessionChoice = .unchanged,
            route: ChatChoiceRoute = .nextMessage
        ) -> ChatPanel {
            ChatPanel(
                conversations: conversations,
                hasLoadedConversations: true,
                selection: .session(portal.sessionId),
                selected: portal,
                launched: nil,
                messages: messages,
                isLoadingMessages: false,
                usage: usage,
                tokens: data.snapshot.sessions.first?.tokens,
                opensIn: "Cursor",
                canLoadOlder: true,
                now: now,
                composer: .followUp(isSending: false, outcome: nil),
                draft: .constant(draft),
                focusRequest: 0,
                actions: ChatActions(),
                links: links,
                isLinksPanelOpen: linksOpen,
                linkFilter: filter,
                tools: ChatComposerTools(
                    info: ChatToolSamples.info(), attachments: attachments, popup: popup, choice: choice, choiceRoute: route),
                scrollRequest: nil
            )
        }

        let shots: [(String, ChatPanel, Bool)] = [
            ("links", panel(draft: "Le studio doit aussi voir les factures, comme sur la capture.",
                            linksOpen: true, attachments: ChatToolSamples.attachments), true),
            ("links-filter", panel(draft: "", linksOpen: true, filter: .links), true),
            ("slash", panel(draft: "/re", popup: ChatPopup(
                kind: .commands, query: "re", token: NSRange(location: 0, length: 3),
                commands: ChatToolSamples.commands, hasLoaded: true)), false),
            ("mention", panel(draft: "Ajoute aussi le scope dans @oid", attachments: [ChatToolSamples.attachments[1]],
                              popup: ChatPopup(kind: .files, query: "oid", token: NSRange(location: 27, length: 4),
                                               files: ChatToolSamples.files, hasLoaded: true)), false),
            ("model", panel(
                draft: "", popup: ChatPopup(kind: .model, models: ChatToolSamples.info().models, selected: 2),
                choice: ChatSessionChoice(model: "sonnet", effort: "high", ultracode: nil)), false),
            ("model-accounts", panel(
                draft: "Ajoute le scope studio au portail",
                popup: ChatPopup(kind: .model, models: ChatToolSamples.accountModels, selected: 5),
                choice: ChatSessionChoice(model: "deepseek-v4-pro[1m]", effort: "high", ultracode: nil, account: "deepseek"),
                route: .launch), false),
            ("effort", panel(
                draft: "", popup: ChatPopup(kind: .effort),
                choice: ChatSessionChoice(model: "sonnet", effort: "high", ultracode: nil)), false),
        ]
        for (name, chat, withLinks) in shots {
            let width: CGFloat = withLinks ? 1440 : 1180
            let height: CGFloat = 860
            try write("window-chat-\(name)-\(suffix).png", scheme: scheme, to: directory) {
                ChatPreviewWindow(data: data, width: width, height: height, panel: chat)
            }
        }

        // « Autre projet »: the short list that scrolls, then filtered.
        let projects = data.workspaces.map { WorkspaceChoice(id: $0.id, name: $0.name, client: $0.client) }
            + ChatToolSamples.moreProjects
        for (name, query) in [("all", ""), ("filtered", "stu")] {
            try write("window-chat-project-list-\(name)-\(suffix).png", scheme: scheme, to: directory) {
                ChatProjectList(projects: projects, query: query) { _ in }
                    .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(Palette.panel))
                    .padding(24)
                    .background(Palette.paper)
            }
        }
    }
}

extension ChatToolSamples {
    /// Enough projects for « Autre projet » to scroll.
    static let moreProjects: [WorkspaceChoice] = [
        "api-passerelle", "Billetterie", "carnet-de-bord", "Documentation", "front-office", "Kiosque",
        "atelier-photo", "Tri sélectif", "widgets",
    ].enumerated().map { WorkspaceChoice(id: Int64(900 + $0.offset), name: $0.element, client: nil) }
}

/// The window replica with the overview behind and the chat over it.
struct ChatPreviewWindow: View {
    let data: WindowSample
    let width: CGFloat
    let height: CGFloat
    var draft = ""
    let panel: ChatPanel

    var body: some View {
        WindowReplica(
            data: data, selection: .overview, title: "Vue d’ensemble", width: width, height: height,
            commandText: draft, commandFocused: true,
            overlay: AnyView(ChatPreviewOverlay(
                panel: panel, contentSize: CGSize(width: width, height: height - 52)))
        ) {
            OverviewView(
                pending: data.snapshot.pending,
                pendingLabel: data.snapshot.pendingLabel,
                workspaces: data.workspaces,
                sessions: data.snapshot.sessions,
                now: WindowSample.now,
                onRequest: { _, _ in },
                onOpenWorkspace: { _ in },
                onDetect: {}
            )
            .pageBody
        }
    }
}

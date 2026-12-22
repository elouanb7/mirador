import AppKit
import MiradorCore
import SwiftUI
import UniformTypeIdentifiers

// MARK: - Card

/// Where « Modèle » and « Effort » sit in the composer, for their lists to open above them.
private struct ToolbarMenuAnchors: PreferenceKey {
    struct Value {
        var model: Anchor<CGRect>?
        var effort: Anchor<CGRect>?
    }

    static var defaultValue: Value { Value() }

    static func reduce(value: inout Value, nextValue: () -> Value) {
        let next = nextValue()
        value.model = next.model ?? value.model
        value.effort = next.effort ?? value.effort
    }
}

private extension ChatPopupKind {
    /// Opened by a click on its button, rather than by a sign typed in the field.
    var opensFromItsButton: Bool { self == .model || self == .effort }
}

/// The composer (`chat_composer`): the chips of the files going with the message, the field,
/// then the toolbar (paperclip, `@`, `/`, the microphone, `accessory` (a new conversation's
/// project), the model, the effort, the send button). The lists open above it. ↩ sends, ⇧↩ adds a line, Échap closes the open list, then
/// the chat; while dictating, ↩ and Échap stop the recording. Files and images dropped or
/// pasted on it are joined.
struct ChatComposerCard<Send: View>: View {
    @Binding var text: String
    let placeholder: String
    /// « Réponse proposée » : shown instead of the placeholder while the field is empty; Tab
    /// writes it in the field.
    var suggestion: String? = nil
    let focusRequest: Int
    var isEditable = true
    let tools: ChatComposerTools
    let actions: ChatComposerActions
    /// « Dictée »: the microphone in the toolbar, the words heard in the field.
    var dictation: DictationController? = nil
    /// After the microphone: the project of a new conversation (`ChatProjectChip`).
    var accessory: AnyView? = nil
    let onSubmit: () -> Void
    let onEscape: () -> Void
    @ViewBuilder var send: Send

    @Environment(\.chatStaticRendering) private var isStatic
    @State private var height: CGFloat = ComposerTextView.lineHeight * 2
    @State private var isFocused = false
    @State private var isDropTargeted = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var shape: RoundedRectangle { RoundedRectangle(cornerRadius: 14, style: .continuous) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            // The list's anchor: its bottom 8 pt above the card, growing upwards over the thread.
            // The model's and the effort's lists open from their buttons instead (below).
            Color.clear
                .frame(height: 0)
                .overlay(alignment: .bottomLeading) {
                    if let popup = tools.popup, !popup.kind.opensFromItsButton {
                        ChatPopupList(popup: popup, tools: tools, actions: actions)
                            .onOutsideClick(keepsTyping: popup.token != nil, perform: actions.closePopup)
                            .padding(.bottom, 8)
                            // Comes in softly; goes at once (no row clicked while it fades).
                            .transition(.asymmetric(insertion: .opacity, removal: .identity))
                    }
                }
                .animation(reduceMotion ? nil : .easeOut(duration: 0.12), value: tools.popup != nil)
                .zIndex(1)
            card
        }
        // « Modèle » and « Effort »: their list right above the button clicked, rather than above
        // the card's right end, far from a button that the send buttons pushed to the left (17
        // December). Its right edge on the button's: the buttons sit at the right, so that edge
        // stays put while a choice changes the button's label, and the list with it.
        .overlayPreferenceValue(ToolbarMenuAnchors.self) { anchors in
            GeometryReader { proxy in
                if let popup = tools.popup, popup.kind.opensFromItsButton,
                   let anchor = popup.kind == .model ? anchors.model : anchors.effort {
                    let button = proxy[anchor]
                    let width = proxy.size.width
                    Color.clear
                        .frame(width: width, height: 0)
                        .overlay(alignment: .bottomLeading) {
                            ChatPopupList(popup: popup, tools: tools, actions: actions)
                                .onOutsideClick(keepsTyping: false, perform: actions.closePopup)
                                .alignmentGuide(.leading) { list in
                                    -max(0, min(button.maxX - list.width, width - list.width))
                                }
                                .padding(.bottom, 6)
                                .transition(.asymmetric(insertion: .opacity, removal: .identity))
                        }
                        .offset(y: button.minY)
                }
            }
            .animation(reduceMotion ? nil : .easeOut(duration: 0.12), value: tools.popup != nil)
        }
    }

    private var card: some View {
        VStack(alignment: .leading, spacing: 0) {
            if !tools.attachments.isEmpty || tools.issue != nil {
                FlowLayout(spacing: 8, lineSpacing: 8) {
                    if let issue = tools.issue {
                        LinearIssueChip(task: issue, onRemove: actions.detachIssue)
                    }
                    ForEach(tools.attachments) { attachment in
                        AttachmentChip(attachment: attachment) { actions.removeAttachment(attachment.id) }
                    }
                }
                .padding(.horizontal, 10)
                .padding(.top, 10)
            }
            field
                .padding(.horizontal, 14)
                .padding(.top, 10)
                .padding(.bottom, 4)
                .frame(maxWidth: .infinity, alignment: .leading)
            toolbar
                .padding(.horizontal, 8)
                .padding(.top, 6)
                .padding(.bottom, 8)
        }
        .background(shape.fill(Palette.panel))
        .overlay {
            shape.strokeBorder(
                isDropTargeted ? Palette.focusRing : (isFocused ? Palette.focusRing.opacity(0.6) : Palette.panelEdge),
                lineWidth: isDropTargeted ? 1.5 : 1
            )
        }
        .overlay {
            if isDropTargeted {
                shape.fill(Palette.runSoft.opacity(0.35)).allowsHitTesting(false)
            }
        }
        .modifier(DropFiles(isEnabled: tools.canAttach && !isStatic, isTargeted: $isDropTargeted, receive: receive))
    }

    /// The field holds the words being dictated: no placeholder over them.
    private var isDictating: Bool { dictation?.holdsField ?? false }

    @ViewBuilder
    private var field: some View {
        if isStatic, let heard = dictation?.previewText {
            // Previews: the draft, then the words heard so far in gray.
            Text("\(text)\(Text(text.isEmpty ? heard : " " + heard).foregroundStyle(Palette.ink3))")
                .font(.bodyText)
                .lineSpacing(Theme.LineSpacing.body)
                .foregroundStyle(Palette.ink)
                .fixedSize(horizontal: false, vertical: true)
                .frame(minHeight: ComposerTextView.lineHeight * 2, alignment: .topLeading)
        } else if isStatic, text.isEmpty, let suggestion {
            ReplySuggestionPlaceholder(text: suggestion)
                .frame(minHeight: ComposerTextView.lineHeight * 2, alignment: .topLeading)
        } else if isStatic {
            Text(text.isEmpty ? placeholder : text)
                .font(.bodyText)
                .lineSpacing(Theme.LineSpacing.body)
                .foregroundStyle(text.isEmpty ? Palette.ink3 : Palette.ink)
                .fixedSize(horizontal: false, vertical: true)
                .frame(minHeight: ComposerTextView.lineHeight * 2, alignment: .topLeading)
                // Previews: a long draft pushes the toolbar down, as the real field does.
                .fixedSize(horizontal: false, vertical: true)
        } else {
            ZStack(alignment: .topLeading) {
                ComposerTextView(
                    text: $text,
                    height: $height,
                    isFocused: $isFocused,
                    focusRequest: focusRequest,
                    isEditable: isEditable,
                    minLines: 2,
                    isPopupOpen: tools.popup != nil,
                    popupTakesSides: tools.popup?.kind == .effort,
                    suggestion: suggestion,
                    accessibilityLabel: placeholder,
                    onSubmit: onSubmit,
                    onEscape: onEscape,
                    onToken: actions.token,
                    onPopupKey: { key in
                        switch key {
                        case .up: actions.movePopup(-1)
                        case .down: actions.movePopup(1)
                        case .left: actions.stepEffort(-1)
                        case .right: actions.stepEffort(1)
                        case .choose: actions.choose(nil)
                        case .close: actions.closePopup()
                        }
                    },
                    onFiles: tools.canAttach ? actions.attach : nil,
                    onPasted: actions.pasted,
                    dictation: dictation
                )
                .frame(height: height)
                .pointerStyle(.horizontalText)
                if isDictating {
                    // The words heard are in the field itself.
                } else if text.isEmpty, let suggestion {
                    ReplySuggestionPlaceholder(text: suggestion)
                } else if text.isEmpty {
                    Text(placeholder)
                        .font(.bodyText)
                        .foregroundStyle(Palette.ink3)
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                }
            }
        }
    }

    private var toolbar: some View {
        HStack(spacing: 4) {
            ToolbarIconButton(
                // Only a launched request (nothing to type) takes no file: one label is enough.
                label: tr("Joindre un fichier ou une image"),
                isEnabled: tools.canAttach && isEditable,
                action: pickFiles
            ) {
                Image(systemName: "paperclip")
                    .font(.system(size: 14))
                    .foregroundStyle(Palette.ink2)
            }
            ToolbarIconButton(
                label: tr("Mentionner un fichier du projet (@)"),
                isOn: tools.popup?.kind == .files || tools.popup?.kind == .projects,
                isEnabled: isEditable,
                action: { toggle(.files) }
            ) {
                Text("@")
                    .font(.system(size: 14))
                    .foregroundStyle(Palette.ink2)
            }
            .opensPopups()
            ToolbarIconButton(
                label: tr("Commandes (/)"),
                isOn: tools.popup?.kind == .commands,
                isEnabled: isEditable,
                action: { toggle(.commands) }
            ) {
                Text("/")
                    .font(.system(size: 14, design: .monospaced))
                    .foregroundStyle(Palette.ink2)
            }
            .opensPopups()
            if let dictation {
                DictationButton(dictation: dictation, isEnabled: isEditable, action: actions.dictate)
                DictationStatus(dictation: dictation)
            }
            if let accessory {
                // Its whole name before the spacer takes any room; the model and the effort
                // (priority 1) still come first.
                accessory
                    .padding(.leading, 2)
                    .layoutPriority(0.5)
            }
            Spacer(minLength: 8)
            // Less text where the card is narrow (the detached conversation).
            ViewThatFits(in: .horizontal) {
                modelAndSend(effort: .title)
                modelAndSend(effort: .level)
                modelAndSend(effort: .bars)
                modelAndSend(effort: .bars, sendsWithIcon: true)
                modelAndSend(effort: nil, sendsWithIcon: true)
            }
            .layoutPriority(1)
        }
    }

    /// The right end of the toolbar; `effort` nil: the send button alone.
    private func modelAndSend(
        effort: ToolbarMenuButton.Style?, sendsWithIcon: Bool = false
    ) -> some View {
        HStack(spacing: 4) {
            if let info = tools.info, let effort {
                ToolbarMenuButton(
                    title: tools.modelTitle,
                    help: tools.choiceHelp,
                    isOn: tools.popup?.kind == .model,
                    isPending: tools.choice.model != nil,
                    action: { toggle(.model) }
                )
                .opensPopups()
                .anchorPreference(key: ToolbarMenuAnchors.self, value: .bounds) { ToolbarMenuAnchors.Value(model: $0) }
                ToolbarMenuButton(
                    title: tools.effortTitle,
                    style: effort,
                    level: tools.ultracode ? nil : tools.effort,
                    ranks: info.efforts.count,
                    help: tools.choiceHelp,
                    isOn: tools.popup?.kind == .effort,
                    isPending: tools.choice.effort != nil || tools.choice.ultracode != nil,
                    action: { toggle(.effort) }
                )
                .opensPopups()
                .anchorPreference(key: ToolbarMenuAnchors.self, value: .bounds) { ToolbarMenuAnchors.Value(effort: $0) }
            }
            send
                .environment(\.sendsWithIcon, sendsWithIcon)
                .padding(.leading, 4)
        }
    }

    private func toggle(_ kind: ChatPopupKind) {
        if tools.popup?.kind == kind || (kind == .files && tools.popup?.kind == .projects) {
            actions.closePopup()
        } else {
            actions.openPopup(kind)
        }
    }

    /// The paperclip: the open panel as a sheet of the window, several files at once.
    private func pickFiles() {
        let panel = NSOpenPanel()
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = true
        panel.prompt = tr("Joindre")
        panel.message = tr("Fichiers et images à joindre au message")
        let attach = actions.attach
        if let window = NSApp.keyWindow {
            panel.beginSheetModal(for: window) { response in
                if response == .OK { attach(panel.urls) }
            }
        } else if panel.runModal() == .OK {
            attach(panel.urls)
        }
    }

    /// Dropped files, or an image without a file (written as PNG first).
    private func receive(_ providers: [NSItemProvider]) {
        let attach = actions.attach
        let loads = providers.map(DroppedItem.load)
        Task { @MainActor in
            var urls: [URL] = []
            for load in loads {
                switch await load() {
                case .file(let url): urls.append(url)
                case .image(let data):
                    if let image = NSImage(data: data), let url = PastedImage.write(image) { urls.append(url) }
                case .none: break
                }
            }
            if !urls.isEmpty { attach(urls) }
        }
    }
}

/// Files and images dropped on the composer (not in the previews: ImageRenderer cannot draw
/// the drop target).
private struct DropFiles: ViewModifier {
    let isEnabled: Bool
    @Binding var isTargeted: Bool
    let receive: ([NSItemProvider]) -> Void

    func body(content: Content) -> some View {
        if isEnabled {
            content.onDrop(of: [.fileURL, .image], isTargeted: $isTargeted) { providers in
                receive(providers)
                return true
            }
        } else {
            content
        }
    }
}

/// What a dropped item gives: a file, or the bytes of an image without one.
private enum DroppedItem: Sendable {
    case file(URL)
    case image(Data)
    case none

    /// Starts reading the item now (the provider lives only during the drop); the result when
    /// awaited.
    static func load(_ provider: NSItemProvider) -> @Sendable () async -> DroppedItem {
        let task: Task<DroppedItem, Never>
        if provider.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier) {
            let stream = AsyncStream<DroppedItem> { continuation in
                _ = provider.loadObject(ofClass: URL.self) { url, _ in
                    continuation.yield(url.map(DroppedItem.file) ?? .none)
                    continuation.finish()
                }
            }
            task = Task { await stream.first { _ in true } ?? .none }
        } else if provider.hasItemConformingToTypeIdentifier(UTType.image.identifier) {
            let stream = AsyncStream<DroppedItem> { continuation in
                _ = provider.loadDataRepresentation(forTypeIdentifier: UTType.image.identifier) { data, _ in
                    continuation.yield(data.map(DroppedItem.image) ?? .none)
                    continuation.finish()
                }
            }
            task = Task { await stream.first { _ in true } ?? .none }
        } else {
            task = Task { .none }
        }
        return { await task.value }
    }
}

extension EnvironmentValues {
    /// The send button without its title, where the composer is too narrow for it.
    @Entry var sendsWithIcon = false
}

/// The send button (`mi-go`): 30 pt on `ink`, an arrow; or « Lancer dans Cursor » for a new
/// conversation. Busy while the message goes into the editor.
struct ChatSendButton: View {
    var title: String? = nil
    /// The message leaves Mirador (the editor opens): ↗ beside the title; ↑ when it stays here.
    var opensElsewhere = true
    let help: String
    let isEnabled: Bool
    let isSending: Bool
    let action: () -> Void

    @State private var isHovered = false
    @Environment(\.sendsWithIcon) private var isIconOnly

    private var shownTitle: String? { isIconOnly ? nil : title }

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                if isSending {
                    ProgressView()
                        .controlSize(.small)
                        .tint(Palette.paper)
                } else {
                    if let shownTitle {
                        Text(shownTitle)
                            .font(.system(size: 12, weight: .medium))
                            .lineLimit(1)
                    }
                    Image(systemName: title == nil || !opensElsewhere ? "arrow.up" : "arrow.up.forward")
                        .font(.system(size: 13, weight: .semibold))
                }
            }
            .foregroundStyle(isEnabled || isSending ? Palette.paper : Palette.ink3)
            .padding(.horizontal, shownTitle == nil ? 0 : 10)
            .frame(minWidth: 30, minHeight: 30, maxHeight: 30)
            .background(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(isEnabled || isSending ? Palette.ink : Palette.controlFill)
            )
            .brightness(isHovered && isEnabled ? 0.07 : 0)
            .contentShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
            .fixedSize()
        }
        .buttonStyle(.plain)
        .disabled(!isEnabled || isSending)
        .onHover { isHovered = $0 }
        .help(help)
        .accessibilityLabel(isSending ? tr("Envoi en cours") : (title ?? tr("Envoyer")))
    }
}

/// A new conversation's send button: « Lancer dans Mirador » (↩) by default, and at its right a
/// ⌄ whose list picks where this one starts, Mirador or one of the editors (« Lancer dans Kiro »
/// ↗ then), and whether it works in an isolated copy of the project. The list answers while the
/// field is still empty.
struct ChatLaunchButton: View {
    let place: ChatLaunchPlace
    /// The editor ↗ opens (« Cursor »): the one picked, else the project's.
    let editorName: String
    let help: String
    let isEnabled: Bool
    let isSending: Bool
    /// What the list shows: the editors, the project, its copy.
    var pick: ChatProjectPick? = nil
    var onChooseMirador: () -> Void = {}
    var onChooseEditor: (EditorView) -> Void = { _ in }
    var onChooseFolder: (ChatFolderChoice) -> Void = { _ in }
    var onChooseMode: (PermissionModeKind?) -> Void = { _ in }
    let action: () -> Void

    @State private var isHovered = false
    @State private var isMenuHovered = false
    @State private var isMenuOpen = false
    @Environment(\.sendsWithIcon) private var isIconOnly

    private var title: String {
        place == .mirador ? tr("Lancer dans Mirador") : tr("Lancer dans \(editorName)")
    }

    private var isLit: Bool { isEnabled || isSending }

    var body: some View {
        HStack(spacing: 0) {
            Button(action: action) {
                HStack(spacing: 6) {
                    if isSending {
                        ProgressView()
                            .controlSize(.small)
                            .tint(Palette.paper)
                    } else {
                        if !isIconOnly {
                            Text(title)
                                .font(.system(size: 12, weight: .medium))
                                .lineLimit(1)
                        }
                        Image(systemName: place == .mirador ? "arrow.up" : "arrow.up.forward")
                            .font(.system(size: 13, weight: .semibold))
                    }
                }
                .foregroundStyle(isLit ? Palette.paper : Palette.ink3)
                .padding(.leading, isIconOnly ? 8 : 10)
                .padding(.trailing, 8)
                .frame(minWidth: 30, minHeight: 30, maxHeight: 30)
                .background(Palette.paper.opacity(isHovered && isEnabled ? 0.07 : 0))
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(!isEnabled || isSending)
            .onHover { isHovered = $0 }
            .help(help)
            .accessibilityLabel(isSending ? tr("Envoi en cours") : title)

            Rectangle()
                .fill(isLit ? Palette.paper.opacity(0.25) : Palette.line)
                .frame(width: 1, height: 16)
                .accessibilityHidden(true)

            Button { isMenuOpen.toggle() } label: {
                Image(systemName: "chevron.down")
                    .font(.system(size: 9, weight: .bold))
                    .foregroundStyle(isLit ? Palette.paper : Palette.ink2)
                    .frame(width: 24, height: 30)
                    .background(Palette.paper.opacity((isMenuHovered || isMenuOpen) && isLit ? 0.07 : 0))
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(isSending)
            .onHover { isMenuHovered = $0 }
            .dropdown(isPresented: $isMenuOpen, edge: .top) {
                ChatLaunchMenu(
                    place: place,
                    pick: pick ?? ChatProjectPick(
                        choices: [], all: [], selected: nil, isPicked: false,
                        isSearching: false, hasQuery: false, isLaunching: false),
                    onChooseMirador: {
                        isMenuOpen = false
                        onChooseMirador()
                    },
                    onChooseEditor: { editor in
                        isMenuOpen = false
                        onChooseEditor(editor)
                    },
                    onChooseFolder: { choice in
                        isMenuOpen = false
                        onChooseFolder(choice)
                    },
                    onChooseMode: { mode in
                        isMenuOpen = false
                        onChooseMode(mode)
                    }
                )
            }
            .help(tr("Où lancer la session : Mirador, sans éditeur, ou un éditeur ; dans une copie isolée ; avec quelles autorisations"))
            .accessibilityLabel(tr("Lieu de la session"))
        }
        .background(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(isLit ? Palette.ink : Palette.controlFill)
        )
        .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
        .fixedSize()
    }
}

/// The list « Lancer »'s ⌄ opens: Mirador (the default), each editor the request can open in
/// (the project's first, each with its own icon), then « Dans une copie isolée », always there,
/// greyed with its reason when it cannot be made, and in Mirador « Autorisations ».
struct ChatLaunchMenu: View {
    let place: ChatLaunchPlace
    let pick: ChatProjectPick
    let onChooseMirador: () -> Void
    let onChooseEditor: (EditorView) -> Void
    let onChooseFolder: (ChatFolderChoice) -> Void
    var onChooseMode: (PermissionModeKind?) -> Void = { _ in }

    private static let width: CGFloat = 300

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 0) {
                heading(tr("Lancer dans"))
                PopupRow(isSelected: false, isEnabled: true, action: onChooseMirador) {
                    row(
                        icon: AnyView(AppIconTile(name: "Mirador", bundleIdentifier: Bundle.main.bundleIdentifier, size: 20)),
                        title: "Mirador", detail: tr("Sans éditeur"), isOn: place == .mirador)
                }
                .help(tr("Claude Code démarre dans Mirador, dans un terminal qu’il garde pour lui ; la conversation se suit dans le chat"))
                ForEach(Array(pick.editors.enumerated()), id: \.element.id) { index, editor in
                    PopupRow(isSelected: false, isEnabled: true, action: { onChooseEditor(editor) }) {
                        row(
                            icon: AnyView(AppIconTile(name: editor.name, bundleIdentifier: editor.bundleIdentifier, size: 20)),
                            title: editor.name, detail: index == 0 ? firstEditorDetail : nil,
                            isOn: place == .editor && pick.editor?.id == editor.id)
                    }
                    .help(tr("\(editor.name) s’ouvre dans le projet, la demande pré-remplie ; l’envoi se fait depuis \(editor.name)"))
                }
            }
            .padding(6)
            Rectangle().fill(Palette.line).frame(height: 1)
            copyRow
                .padding(6)
            // The editor's own sessions go by the editor's setting.
            if place == .mirador, !pick.modes.isEmpty {
                Rectangle().fill(Palette.line).frame(height: 1)
                VStack(alignment: .leading, spacing: 0) {
                    heading(tr("Autorisations"))
                    PermissionModeRows(options: pick.modes, selected: pick.mode, onChoose: onChooseMode)
                }
                .padding(6)
            }
        }
        .frame(width: Self.width)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Lieu de la session"))
    }

    /// Why the first editor comes first.
    private var firstEditorDetail: String {
        pick.hasProject ? tr("Celui du projet") : tr("Celui des Réglages")
    }

    /// « Dans une copie isolée »: ✓ when picked; greyed, with why, without a project or a git
    /// repository.
    @ViewBuilder
    private var copyRow: some View {
        let reason = copyUnavailableReason
        let isOn = pick.folder?.isIsolated == true
        PopupRow(isSelected: false, isEnabled: reason == nil, action: {
            guard let folder = pick.folder else { return }
            var choice = folder.choice
            choice.isIsolated.toggle()
            onChooseFolder(choice)
        }) {
            HStack(alignment: .top, spacing: 10) {
                Image(systemName: "arrow.triangle.branch")
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink2)
                    .frame(width: 20, height: 18)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(tr("Dans une copie isolée"))
                        .font(.system(size: 13))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                    // Why it cannot be made, under it rather than cut at its right.
                    if let reason {
                        Text(reason)
                            .font(.system(size: 11))
                            .foregroundStyle(Palette.ink3)
                            .lineLimit(1)
                    }
                }
                Spacer(minLength: 8)
                Image(systemName: "checkmark")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(Palette.ink2)
                    .frame(height: 18)
                    .opacity(isOn ? 1 : 0)
                    .accessibilityHidden(!isOn)
            }
        }
        .help(copyHelp)
    }

    /// Nil when a copy can be made.
    private var copyUnavailableReason: String? {
        guard pick.hasProject, let folder = pick.folder else { return tr("Choisis d’abord un projet") }
        if folder.sources?.isEmpty == true { return tr("Ce projet n’a pas de dépôt git") }
        return nil
    }

    private var copyHelp: String {
        guard pick.hasProject, let folder = pick.folder else {
            return tr("Une copie isolée se fait à partir du dépôt git d’un projet : choisis d’abord le projet.")
        }
        if folder.sources?.isEmpty == true {
            return tr("Ce projet n’est pas un dépôt git : une copie isolée part d’un dépôt.")
        }
        return tr("La session travaille dans une copie du projet, sur sa propre branche : plusieurs sessions avancent en même temps sans toucher aux mêmes fichiers. Les copies se gèrent sur la page du workspace.")
    }

    private func heading(_ title: String) -> some View {
        Text(title)
            .font(.system(size: 11, weight: .medium))
            .foregroundStyle(Palette.ink3)
            .padding(.horizontal, 10)
            .padding(.top, 4)
            .padding(.bottom, 4)
    }

    private func row(icon: AnyView, title: String, detail: String?, isOn: Bool) -> some View {
        HStack(spacing: 10) {
            icon
            Text(title)
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
            Spacer(minLength: 8)
            if let detail {
                Text(detail)
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
            }
            Image(systemName: "checkmark")
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(Palette.ink2)
                .opacity(isOn ? 1 : 0)
                .accessibilityHidden(!isOn)
        }
    }
}

// MARK: - Text view

/// What the open list does with a key typed in the field.
enum ComposerPopupKey {
    case up, down, left, right, choose, close
}

/// A plain-text NSTextView sized to its lines (`minLines` to eight, then it scrolls). ↩ submits;
/// ⇧↩ and ⌥↩ insert a line; an input method's ↩ only confirms its text; Échap calls
/// `onEscape`. While a list is open above it, ↑ ↓ ↩ Tab Échap are the list's; otherwise Tab in
/// the empty field writes `suggestion`, when there is one. Tells the word
/// under the caret (`@…`, `/…`, read by the core); takes pasted and dropped files.
struct ComposerTextView: NSViewRepresentable {
    @Binding var text: String
    @Binding var height: CGFloat
    @Binding var isFocused: Bool
    /// Bumped by the chat to put the keyboard focus here.
    let focusRequest: Int
    let isEditable: Bool
    var minLines: CGFloat = 1
    var isPopupOpen = false
    /// ← and → are the open list's too (the effort).
    var popupTakesSides = false
    /// Written in the empty field by Tab (« Réponse proposée »).
    var suggestion: String? = nil
    var accessibilityLabel = tr("Message à Claude")
    let onSubmit: () -> Void
    let onEscape: () -> Void
    var onToken: (ComposerToken?, Bool) -> Void = { _, _ in }
    var onPopupKey: (ComposerPopupKey) -> Void = { _ in }
    /// Files pasted or dropped; nil: they go in as text, as usual.
    var onFiles: (([URL]) -> Void)?
    /// A text pasted or dropped, as it went in.
    var onPasted: (String) -> Void = { _ in }
    /// « Dictée »: the field registers itself, the words heard go in at the caret.
    var dictation: DictationController? = nil

    static let font = NSFont.systemFont(ofSize: 13)
    static let lineHeight: CGFloat = ceil(NSLayoutManager().defaultLineHeight(for: font))
    static let maxLines: CGFloat = 8

    func makeCoordinator() -> Coordinator {
        Coordinator(parent: self)
    }

    func makeNSView(context: Context) -> NSScrollView {
        let scroll = ComposerScrollView()
        scroll.drawsBackground = false
        scroll.borderType = .noBorder
        scroll.hasVerticalScroller = true
        scroll.hasHorizontalScroller = false
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay

        let textView = ComposerNSTextView(usingTextLayoutManager: false)
        textView.delegate = context.coordinator
        context.coordinator.textView = textView
        textView.onFocusChange = { [weak coordinator = context.coordinator] focused in
            coordinator?.focusChanged(focused)
        }
        textView.onFiles = { [weak coordinator = context.coordinator] urls in
            guard let onFiles = coordinator?.parent.onFiles else { return false }
            onFiles(urls)
            return true
        }
        textView.onPasted = { [weak coordinator = context.coordinator] text in
            coordinator?.parent.onPasted(text)
        }
        textView.isRichText = false
        textView.importsGraphics = false
        textView.allowsUndo = true
        textView.font = Self.font
        textView.textColor = .labelColor
        textView.insertionPointColor = .controlAccentColor
        textView.drawsBackground = false
        textView.textContainerInset = .zero
        textView.textContainer?.lineFragmentPadding = 0
        textView.textContainer?.widthTracksTextView = true
        textView.isVerticallyResizable = true
        textView.isHorizontallyResizable = false
        textView.autoresizingMask = [.width]
        textView.minSize = .zero
        textView.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: .greatestFiniteMagnitude)
        // Requests are often code: no smart quotes, dashes or replacements.
        textView.isAutomaticQuoteSubstitutionEnabled = false
        textView.isAutomaticDashSubstitutionEnabled = false
        textView.isAutomaticTextReplacementEnabled = false
        textView.isAutomaticSpellingCorrectionEnabled = false
        // macOS's gray predictions are marked text in the field: they would hide the `@…` being
        // typed from its list, and go into the draft.
        textView.inlinePredictionType = .no
        textView.string = text
        textView.setAccessibilityLabel(accessibilityLabel)
        scroll.documentView = textView
        dictation?.field = context.coordinator
        return scroll
    }

    func updateNSView(_ scroll: NSScrollView, context: Context) {
        context.coordinator.parent = self
        guard let textView = scroll.documentView as? NSTextView else { return }
        if let dictation, dictation.field !== context.coordinator {
            dictation.field = context.coordinator
        }
        // While dictating, the field shows words the draft does not have yet.
        if textView.string != text, !textView.hasMarkedText(), !context.coordinator.isDictating {
            if let composer = textView as? ComposerNSTextView {
                composer.replaceText(text)
            } else {
                textView.string = text
            }
            context.coordinator.measure(textView)
        }
        textView.isEditable = isEditable
        textView.setAccessibilityLabel(accessibilityLabel)
        if context.coordinator.focusRequest != focusRequest {
            context.coordinator.focusRequest = focusRequest
            // The view may not be in its window yet on the first pass.
            DispatchQueue.main.async {
                guard let window = textView.window else { return }
                window.makeFirstResponder(textView)
                textView.setSelectedRange(NSRange(location: (textView.string as NSString).length, length: 0))
            }
        }
    }

    @MainActor
    final class Coordinator: NSObject, NSTextViewDelegate, DictationField {
        var parent: ComposerTextView
        var focusRequest = -1
        weak var textView: ComposerNSTextView?
        /// Where the dictated text goes (UTF-16), while dictating.
        private var dictationAnchor: Int?
        /// The gray words now at the anchor, not in the draft.
        private var heardLength = 0

        var isDictating: Bool { dictationAnchor != nil }

        init(parent: ComposerTextView) {
            self.parent = parent
        }

        func textDidChange(_ notification: Notification) {
            guard let textView = notification.object as? NSTextView else { return }
            parent.text = textView.string
            measure(textView)
            reportToken(textView, fromEdit: true)
        }

        func textViewDidChangeSelection(_ notification: Notification) {
            guard let textView = notification.object as? NSTextView, textView.window?.firstResponder === textView else { return }
            reportToken(textView, fromEdit: false)
        }

        /// The `@…` or `/…` word under the caret, as the core reads it; after this pass of
        /// updates (the selection also moves while SwiftUI sets the text).
        private func reportToken(_ textView: NSTextView, fromEdit: Bool) {
            guard !textView.hasMarkedText(), !isDictating else { return }
            let selection = textView.selectedRange()
            let token = selection.length == 0
                ? composerToken(text: textView.string, caret: UInt32(clamping: selection.location))
                : nil
            DispatchQueue.main.async { [weak self] in self?.parent.onToken(token, fromEdit) }
        }

        func textView(_ textView: NSTextView, doCommandBy selector: Selector) -> Bool {
            if isDictating, let dictation = parent.dictation {
                // ↩ and Échap stop the recording; the other commands wait for the text.
                switch selector {
                case #selector(NSResponder.insertNewline(_:)), #selector(NSResponder.cancelOperation(_:)):
                    if dictation.isRecording { dictation.stop() } else if case .preparing = dictation.phase { dictation.cancel() }
                    return true
                default:
                    return true
                }
            }
            let popup = parent.isPopupOpen
            switch selector {
            case #selector(NSResponder.insertNewline(_:)):
                if textView.hasMarkedText() { return false }
                if NSApp.currentEvent?.modifierFlags.contains(.shift) == true {
                    textView.insertNewlineIgnoringFieldEditor(nil)
                    return true
                }
                if popup {
                    parent.onPopupKey(.choose)
                } else {
                    parent.onSubmit()
                }
                return true
            case #selector(NSResponder.insertTab(_:)) where popup:
                parent.onPopupKey(.choose)
                return true
            case #selector(NSResponder.insertTab(_:)) where textView.string.isEmpty && parent.suggestion != nil:
                // « Réponse proposée » : written as if typed (undo, caret at the end), never sent.
                textView.insertText(parent.suggestion ?? "", replacementRange: textView.selectedRange())
                return true
            case #selector(NSResponder.moveUp(_:)) where popup:
                parent.onPopupKey(.up)
                return true
            case #selector(NSResponder.moveDown(_:)) where popup:
                parent.onPopupKey(.down)
                return true
            case #selector(NSResponder.moveLeft(_:)) where popup && parent.popupTakesSides:
                parent.onPopupKey(.left)
                return true
            case #selector(NSResponder.moveRight(_:)) where popup && parent.popupTakesSides:
                parent.onPopupKey(.right)
                return true
            case #selector(NSResponder.cancelOperation(_:)):
                if popup {
                    parent.onPopupKey(.close)
                } else {
                    parent.onEscape()
                }
                return true
            default:
                return false
            }
        }

        func focusChanged(_ focused: Bool) {
            DispatchQueue.main.async { [weak self] in self?.parent.isFocused = focused }
        }

        // MARK: Dictation

        private static var typingAttributes: [NSAttributedString.Key: Any] {
            [.font: ComposerTextView.font, .foregroundColor: NSColor.labelColor]
        }

        func dictationBegan() {
            guard let textView, let storage = textView.textStorage else { return }
            if isDictating { dictationEnded(with: nil) }
            let selection = textView.selectedRange()
            let anchor = min(NSMaxRange(selection), storage.length)
            textView.breakUndoCoalescing()
            dictationAnchor = anchor
            heardLength = 0
            textView.holdsEdits = true
            textView.setSelectedRange(NSRange(location: anchor, length: 0))
        }

        /// The words heard replace the previous ones, outside the undo history and the draft.
        func dictationShows(_ text: String) {
            guard let textView, let storage = textView.textStorage, let anchor = dictationAnchor else { return }
            let current = NSRange(location: anchor, length: heardLength)
            guard NSMaxRange(current) <= storage.length else { return }
            let string = storage.string as NSString
            let (lead, trail) = spaces(for: text, at: anchor, skipping: heardLength, in: string)
            let shown = text.isEmpty ? "" : lead + text + trail
            storage.beginEditing()
            storage.replaceCharacters(
                in: current,
                with: NSAttributedString(string: shown, attributes: [
                    .font: ComposerTextView.font, .foregroundColor: NSColor.secondaryLabelColor,
                ]))
            storage.endEditing()
            heardLength = (shown as NSString).length
            let caret = NSRange(location: anchor + heardLength, length: 0)
            textView.setSelectedRange(caret)
            textView.scrollRangeToVisible(caret)
            measure(textView)
        }

        @discardableResult
        func dictationEnded(with text: String?) -> DictatedText? {
            guard let anchor = dictationAnchor else { return nil }
            dictationAnchor = nil
            let heard = NSRange(location: anchor, length: heardLength)
            heardLength = 0
            guard let textView, let storage = textView.textStorage else { return nil }
            textView.holdsEdits = false
            if heard.length > 0, NSMaxRange(heard) <= storage.length {
                storage.beginEditing()
                storage.replaceCharacters(in: heard, with: "")
                storage.endEditing()
            }
            guard let text, !text.isEmpty, anchor <= storage.length else {
                measure(textView)
                return nil
            }
            let (lead, trail) = spaces(for: text, at: anchor, skipping: 0, in: storage.string as NSString)
            let written = lead + text + trail
            // Written as if typed: one step of ⌘Z, the draft follows (`textDidChange`).
            textView.typingAttributes = Self.typingAttributes
            textView.breakUndoCoalescing()
            textView.insertText(written, replacementRange: NSRange(location: anchor, length: 0))
            textView.breakUndoCoalescing()
            return DictatedText(
                range: NSRange(location: anchor, length: (written as NSString).length),
                lead: lead, trail: trail, raw: text)
        }

        @discardableResult
        func dictationReviewed(_ dictated: DictatedText, text: String) -> Bool {
            guard !isDictating, let textView, let storage = textView.textStorage else { return false }
            let string = storage.string as NSString
            // Changed meanwhile: the user's text stays.
            guard NSMaxRange(dictated.range) <= string.length,
                  string.substring(with: dictated.range) == dictated.written
            else { return false }
            let replacement = dictated.lead + text + dictated.trail
            let selection = textView.selectedRange()
            textView.typingAttributes = Self.typingAttributes
            textView.breakUndoCoalescing()
            textView.insertText(replacement, replacementRange: dictated.range)
            textView.breakUndoCoalescing()
            // The caret stays where the user left it.
            let delta = (replacement as NSString).length - dictated.range.length
            if selection.location >= NSMaxRange(dictated.range) {
                textView.setSelectedRange(NSRange(location: selection.location + delta, length: selection.length))
            } else if NSMaxRange(selection) <= dictated.range.location {
                textView.setSelectedRange(selection)
            }
            return true
        }

        /// The spaces around a text written at `anchor`, the `skipping` characters there aside
        /// (the gray words it replaces).
        private func spaces(for text: String, at anchor: Int, skipping: Int, in string: NSString) -> (lead: String, trail: String) {
            let before = anchor > 0 ? string.substring(with: NSRange(location: anchor - 1, length: 1)).last : nil
            let next = anchor + skipping
            let after = next < string.length ? string.substring(with: NSRange(location: next, length: 1)).first : nil
            return DictationSplice.spaces(for: text, before: before, after: after)
        }

        /// `minLines` to eight lines high, then the text scrolls.
        func measure(_ textView: NSTextView) {
            guard let layout = textView.layoutManager, let container = textView.textContainer else { return }
            layout.ensureLayout(for: container)
            let used = layout.usedRect(for: container).height
            let lines = ComposerTextView.lineHeight
            let next = min(max(ceil(used), lines * parent.minLines), lines * ComposerTextView.maxLines)
            if abs(next - parent.height) > 0.5 {
                DispatchQueue.main.async { [weak self] in self?.parent.height = next }
            }
        }
    }
}

/// The field's window on its text. A new line grows the text first and this window a moment later:
/// the text view then hears nothing, and kept the text pointer to the lines it had before (an
/// arrow on the last one).
final class ComposerScrollView: NSScrollView {
    override func setFrameSize(_ newSize: NSSize) {
        let old = frame.size
        super.setFrameSize(newSize)
        guard old != newSize, let text = documentView else { return }
        text.updateTrackingAreas()
        window?.invalidateCursorRects(for: contentView)
        window?.invalidateCursorRects(for: text)
    }
}

/// Tells the composer when it gains or loses the keyboard focus (for its ring), and hands it
/// the files pasted or dropped on it (an image without a file is written as PNG first).
final class ComposerNSTextView: NSTextView {
    var onFocusChange: ((Bool) -> Void)?
    /// Takes files; false when the composer does not join files (then they go in as text).
    var onFiles: (([URL]) -> Bool)?
    var onPasted: ((String) -> Void)?
    /// The field's own undo history. The window's would outlive the field (the chat closes,
    /// the conversation changes) and ⌘Z would then replay an edit on a freed text view.
    private let ownUndoManager = UndoManager()

    override var undoManager: UndoManager? { ownUndoManager }

    /// While dictating: typing, pasting and ⌘Z wait until the dictated text is in.
    var holdsEdits = false

    override func shouldChangeText(in affectedCharRange: NSRange, replacementString: String?) -> Bool {
        if holdsEdits { return false }
        return super.shouldChangeText(in: affectedCharRange, replacementString: replacementString)
    }

    /// The pasteboard `paste` reads; the general one, a private one in tests.
    var pasteboard: NSPasteboard = .general

    /// Text set by the app (sent, cleared, a suggestion taken): the edits before it no longer
    /// apply to the text, so they cannot be undone.
    func replaceText(_ text: String) {
        string = text
        ownUndoManager.removeAllActions()
    }

    /// Images and files read too, so that « Coller » stays on for them (a plain-text view
    /// only takes text).
    override var readablePasteboardTypes: [NSPasteboard.PasteboardType] {
        guard onFiles != nil else { return super.readablePasteboardTypes }
        return super.readablePasteboardTypes + [.fileURL, .png, .tiff]
    }

    /// Takes the keyboard focus as soon as it is in a window, once: a field opened by a click.
    var focusesOnAppear = false

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard focusesOnAppear, window != nil else { return }
        focusesOnAppear = false
        // SwiftUI is still laying the window out.
        DispatchQueue.main.async { [weak self] in self?.window?.makeFirstResponder(self) }
    }

    override func becomeFirstResponder() -> Bool {
        let accepted = super.becomeFirstResponder()
        if accepted { onFocusChange?(true) }
        return accepted
    }

    override func resignFirstResponder() -> Bool {
        let accepted = super.resignFirstResponder()
        if accepted { onFocusChange?(false) }
        return accepted
    }

    override func paste(_ sender: Any?) {
        let files = PastedImage.files(from: pasteboard)
        if !files.isEmpty, onFiles?(files) == true { return }
        guard let text = pasteboard.string(forType: .string) else { return }
        onPasted?(text)
        // AppKit pastes the general one only.
        guard pasteboard === NSPasteboard.general else {
            readSelection(from: pasteboard, type: .string)
            return
        }
        super.paste(sender)
    }

    /// « Coller » stays on for an image or files: a plain-text view only allows text, so ⌘V on
    /// a capture never reached `paste`.
    override func validateUserInterfaceItem(_ item: any NSValidatedUserInterfaceItem) -> Bool {
        if item.action == #selector(paste(_:)), onFiles != nil, PastedImage.hasFiles(in: pasteboard) {
            return true
        }
        return super.validateUserInterfaceItem(item)
    }

    override func validateMenuItem(_ item: NSMenuItem) -> Bool {
        if item.action == #selector(paste(_:)), onFiles != nil, PastedImage.hasFiles(in: pasteboard) {
            return true
        }
        return super.validateMenuItem(item)
    }

    /// ⌘V reaches the field even when the menu bar's « Coller » is off or missing (the app
    /// runs without a Dock icon).
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        // ⌘Z and ⇧⌘Z wait too: the history does not know the words being dictated.
        if holdsEdits, window?.firstResponder === self, flags == .command || flags == [.command, .shift],
           event.charactersIgnoringModifiers?.lowercased() == "z"
        {
            return true
        }
        if window?.firstResponder === self, flags == .command,
           event.charactersIgnoringModifiers?.lowercased() == "v",
           onFiles != nil, PastedImage.hasFiles(in: pasteboard)
        {
            paste(nil)
            return true
        }
        return super.performKeyEquivalent(with: event)
    }

    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        let files = PastedImage.files(from: sender.draggingPasteboard)
        if !files.isEmpty, onFiles?(files) == true { return true }
        // Moved within the field, the words stay the user's.
        if sender.draggingSource as? NSTextView !== self,
           let text = sender.draggingPasteboard.string(forType: .string)
        {
            onPasted?(text)
        }
        return super.performDragOperation(sender)
    }
}

// MARK: - Project of a new conversation

/// The project a new conversation opens in: the suggestion's pills (the chosen one in accent),
/// « Autre projet » for any workspace, and what ↩ does.
struct ChatProjectPick: Equatable {
    /// Up to three projects, most likely first (the user's pick in front).
    var choices: [WorkspaceChoice]
    /// Every workspace shown, for « Autre projet ».
    var all: [WorkspaceChoice]
    /// The project ↩ launches in.
    var selected: Int64?
    /// The user picked it (otherwise the model or the keywords did).
    var isPicked: Bool
    var isSearching: Bool
    /// The request is long enough to look for a project.
    var hasQuery: Bool
    var isLaunching: Bool
    /// « Sans workspace » : the scratch folder rather than a project.
    var isNoWorkspace = false
    /// That folder (`~/Mirador`), once read.
    var noWorkspaceFolder: String?
    /// Where « Lancer » starts the session: Mirador, or the editor picked in its menu.
    var launchPlace: ChatLaunchPlace = .mirador
    /// The editors « Lancer »'s menu offers: the project's first (the core's `launch_editors`).
    var editors: [EditorView] = []
    /// The one picked there; nil: the first.
    var editorId: String?
    /// In the project or in an isolated copy (« Lancer »'s menu). Nil with « Sans workspace ».
    var folder: ChatFolderPick? = nil
    /// The permission modes « Lancer »'s menu offers in Mirador, Claude Code's setting first.
    var modes: [PermissionModeOption] = []
    /// The one picked there; nil: Claude Code's setting.
    var mode: PermissionModeKind?

    /// The line of the mode picked, when it applies: a session started in Mirador.
    var pickedMode: PermissionModeOption? {
        guard launchesInMirador, let mode else { return nil }
        return modes.first { $0.mode == mode }
    }

    /// The session starts in Mirador rather than in the editor.
    var launchesInMirador: Bool { launchPlace == .mirador }

    /// The editor « Lancer dans … » opens: the one picked, else the project's.
    var editor: EditorView? {
        editors.first { $0.id == editorId } ?? editors.first
    }

    /// A project is chosen (not « Sans workspace »): a copy of it can be made.
    var hasProject: Bool { selected != nil && !isNoWorkspace }

    /// The project ↩ launches in, among those shown.
    var current: WorkspaceChoice? {
        guard let selected else { return nil }
        return choices.first { $0.id == selected } ?? all.first { $0.id == selected }
    }

    /// It is the user's turn: projects were found, none is chosen.
    var needsChoice: Bool {
        current == nil && !isNoWorkspace && hasQuery && !isSearching && !choices.isEmpty
    }
}

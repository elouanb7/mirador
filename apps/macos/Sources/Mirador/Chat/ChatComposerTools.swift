import AppKit
import ImageIO
import MiradorCore
import SwiftUI
import UniformTypeIdentifiers

// The composer's tools, at the level of Claude Code's own panel: `@` for a project file, `/`
// for a command, files and images joined, the model and the effort shown. What a message
// becomes, and what can reach Claude Code, is the core's (chat_tools): the views only gather.

// MARK: - State

/// A file going with the next message: a project file picked with `@`, or a file dropped,
/// pasted or picked with the paperclip. Sent as `@path` after the text (core, `compose`).
struct ChatAttachment: Identifiable, Equatable {
    enum Kind: Equatable {
        /// Picked with `@`: `path` is relative to the project, as the core listed it.
        case mention
        /// Joined: `path` is absolute; the core copies it into the project when it is outside.
        case file
        case image
    }

    let id: UUID
    var kind: Kind
    var path: String
    /// What the chip shows: the mention's path, the joined file's name.
    var name: String

    init(id: UUID = UUID(), kind: Kind, path: String, name: String) {
        self.id = id
        self.kind = kind
        self.path = path
        self.name = name
    }

    /// The image formats Claude Code reads; any other image is converted to PNG first.
    static let readableImageTypes: Set<String> = ["png", "jpg", "jpeg", "gif", "webp"]

    /// Files from a drop, a paste or the paperclip: folders left out, images in a format Claude
    /// Code does not read converted to PNG (in the temporary folder).
    static func joined(_ urls: [URL]) -> [ChatAttachment] {
        urls.compactMap { url -> ChatAttachment? in
            guard url.isFileURL else { return nil }
            var isFolder: ObjCBool = false
            guard FileManager.default.fileExists(atPath: url.path, isDirectory: &isFolder), !isFolder.boolValue else {
                return nil
            }
            let isImage = UTType(filenameExtension: url.pathExtension)?.conforms(to: .image) ?? false
            guard isImage else {
                return ChatAttachment(kind: .file, path: url.path, name: url.lastPathComponent)
            }
            if readableImageTypes.contains(url.pathExtension.lowercased()) {
                return ChatAttachment(kind: .image, path: url.path, name: url.lastPathComponent)
            }
            guard let image = NSImage(contentsOf: url),
                  let png = PastedImage.write(image, name: url.deletingPathExtension().lastPathComponent)
            else { return nil }
            return ChatAttachment(kind: .image, path: png.path, name: png.lastPathComponent)
        }
    }

    static func mention(_ file: WorkspaceFileView) -> ChatAttachment {
        ChatAttachment(kind: .mention, path: file.path, name: file.path)
    }
}

/// An image pasted or dropped without a file (a screenshot, a picture from a page): written as
/// PNG in the temporary folder, then joined like any file.
enum PastedImage {
    static func write(_ image: NSImage, name: String? = nil) -> URL? {
        guard let tiff = image.tiffRepresentation,
              let bitmap = NSBitmapImageRep(data: tiff),
              let png = bitmap.representation(using: .png, properties: [:])
        else { return nil }
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Mirador/Images", isDirectory: true)
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let formatter = DateFormatter()
            formatter.dateFormat = "yyyyMMdd-HHmmss"
            let stem = name ?? "image-\(formatter.string(from: Date()))"
            var url = folder.appendingPathComponent(stem).appendingPathExtension("png")
            var index = 2
            while FileManager.default.fileExists(atPath: url.path) {
                url = folder.appendingPathComponent("\(stem)-\(index)").appendingPathExtension("png")
                index += 1
            }
            try png.write(to: url)
            return url
        } catch {
            return nil
        }
    }

    /// The pasteboard holds files or an image (not text that also comes as a picture).
    static func hasFiles(in pasteboard: NSPasteboard) -> Bool {
        pasteboard.canReadObject(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true])
            || isImage(pasteboard)
    }

    /// An image, as a capture or a browser's « Copier l'image » gives it. Text copied from a
    /// document or a spreadsheet often comes with a picture of itself too: text of more than
    /// one word wins then (a browser puts the image's address next to it, one word).
    static func isImage(_ pasteboard: NSPasteboard) -> Bool {
        guard NSImage.canInit(with: pasteboard) else { return false }
        guard let text = pasteboard.string(forType: .string)?.trimmingCharacters(in: .whitespacesAndNewlines),
              !text.isEmpty
        else { return true }
        return !text.contains(where: \.isWhitespace)
            && pasteboard.availableType(from: [.rtf, .rtfd]) == nil
    }

    /// The files of a pasteboard, or else its image written as PNG; empty when it holds text
    /// only (then the text view pastes it as usual).
    static func files(from pasteboard: NSPasteboard) -> [URL] {
        let urls = pasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
        if !urls.isEmpty { return urls }
        guard isImage(pasteboard),
              let image = NSImage(pasteboard: pasteboard),
              let url = write(image)
        else { return [] }
        return [url]
    }
}

/// The lists that open above the composer.
enum ChatPopupKind: Equatable {
    /// `@`: the project's files.
    case files
    /// `@` in a new conversation whose project is not chosen yet: the projects, then the files
    /// of the one picked.
    case projects
    /// `/`: the commands.
    case commands
    /// The models.
    case model
    /// The effort and Ultracode.
    case effort
}

/// How the model and the effort picked reach Claude Code.
enum ChatChoiceRoute: Equatable {
    /// `/model` and `/effort` sent in the conversation before the next message.
    case nextMessage
    /// The same, once Claude's turn under way is over.
    case afterTurn
    /// In the terminal of the session Mirador runs, right away, even while Claude works.
    case live
    /// The same, once the user has answered what Claude waits for.
    case afterAnswer
    /// The options of the session Mirador starts.
    case launch
    /// Not from here: the core says why.
    case unavailable
}

/// The list open above the composer: what it completes, its rows, the row ↩ chooses.
struct ChatPopup: Equatable {
    var kind: ChatPopupKind
    /// What was typed after the `@` or the `/`.
    var query = ""
    /// The typed word the choice replaces (UTF-16 range in the draft); nil when the list was
    /// opened with its button.
    var token: NSRange?
    var files: [WorkspaceFileView] = []
    var commands: [SlashCommandView] = []
    var projects: [WorkspaceChoice] = []
    /// The models, when one can be picked.
    var models: [ChatModelOption] = []
    /// The rows were read for `query` at least once.
    var hasLoaded = false
    var selected = 0

    var rowCount: Int {
        switch kind {
        case .files: files.count
        case .commands: commands.count
        case .projects: projects.count
        case .model: models.count
        case .effort: 0
        }
    }

    /// A row ↩ can choose (a command the route cannot carry cannot be).
    func isChoosable(_ index: Int) -> Bool {
        switch kind {
        case .files: files.indices.contains(index)
        case .commands: commands.indices.contains(index) && commands[index].unavailable == nil
        case .projects: projects.indices.contains(index)
        case .model: models.indices.contains(index)
        case .effort: false
        }
    }

    /// The next choosable row from `selected`, `delta` rows away, wrapping around.
    func moved(_ delta: Int) -> Int {
        let count = rowCount
        guard count > 0 else { return 0 }
        var index = selected
        for _ in 0..<count {
            index = (index + delta + count) % count
            if isChoosable(index) { return index }
        }
        return selected
    }
}

/// The composer's tools for the selection, as the panel draws them.
struct ChatComposerTools: Equatable {
    var info: ChatComposerInfo?
    var attachments: [ChatAttachment] = []
    /// The Linear issue the new conversation is about (Linear/LinearLaunch.swift).
    var issue: LinearIssueTask?
    /// Said with an issue when Claude Code cannot read it.
    var missingIssueTools: LinearAgentTools?
    var popup: ChatPopup?
    /// Files can be joined (a project is known).
    var canAttach = true
    /// What the user picked for the next message, or for the launch.
    var choice = ChatSessionChoice.unchanged
    var choiceRoute = ChatChoiceRoute.unavailable

    var canChooseModel: Bool { choiceRoute != .unavailable && choiceRoute != .afterAnswer }

    /// The models of the list: at the launch, those of each key saved as well.
    var offeredModels: [ChatModelOption] {
        guard let info else { return [] }
        return choiceRoute == .launch && !info.launchModels.isEmpty ? info.launchModels : info.models
    }

    /// The model the next message will have: the one picked, else the session's, else the one of
    /// « Compte par défaut » when that is a key.
    var currentModel: ChatModelOption? {
        if let picked = choice.model {
            return offeredModels.first { $0.alias == picked && $0.account == choice.account }
        }
        if choiceRoute == .launch { return info?.launchDefault }
        return offeredModels.first { $0.alias == info?.currentModelAlias }
    }

    /// « Opus 5.5 », « Kimi K3 · API » when a key pays, or « Modèle » when the session does not
    /// tell (a new one).
    var modelTitle: String {
        if choice.model != nil || choiceRoute == .launch, let model = currentModel {
            return model.billed ? "\(model.label) · API" : model.label
        }
        return info?.currentModel ?? tr("Modèle")
    }

    var effort: ChatEffortOption? {
        let level = choice.effort ?? info?.currentEffort
        return info?.efforts.first { $0.level == level }
    }

    var ultracode: Bool { choice.ultracode ?? info?.ultracode ?? false }

    /// « Effort élevé », « Ultracode », or « Effort ».
    var effortTitle: String {
        if ultracode { return "Ultracode" }
        guard let effort else { return tr("Effort") }
        return tr("Effort \(effort.label.lowercased())")
    }

    /// How the choice goes, or why there is none.
    var choiceHelp: String {
        switch choiceRoute {
        case .nextMessage, .live, .unavailable: info?.modelAndEffortHelp ?? ""
        case .afterAnswer: tr("Claude attend ta réponse : le modèle et l’effort se changent juste après.")
        case .afterTurn: tr("Claude travaille : le choix part avec le premier message envoyé après son tour, pour cette conversation seulement.")
        case .launch: info?.launchModelAndEffortHelp ?? ""
        }
    }
}

/// What the composer's tools do (all after a key or a click).
struct ChatComposerActions {
    /// The word under the caret changed (`fromEdit`: by typing, not by moving the caret).
    var token: (ComposerToken?, _ fromEdit: Bool) -> Void = { _, _ in }
    var openPopup: (ChatPopupKind) -> Void = { _ in }
    var closePopup: () -> Void = {}
    /// ↑ (−1) or ↓ (+1) in the open list.
    var movePopup: (Int) -> Void = { _ in }
    /// ↩, Tab or a click on a row (nil: the selected one).
    var choose: (Int?) -> Void = { _ in }
    /// The model, the effort and Ultracode, for the next message or the launch.
    var pickEffort: (String) -> Void = { _ in }
    var pickUltracode: (Bool) -> Void = { _ in }
    /// ← (−1) or → (+1) in the effort's list.
    var stepEffort: (Int) -> Void = { _ in }
    var attach: ([URL]) -> Void = { _ in }
    /// A text was pasted or dropped in the field.
    var pasted: (String) -> Void = { _ in }
    var removeAttachment: (UUID) -> Void = { _ in }
    /// Takes the Linear issue off the new conversation; its words stay.
    var detachIssue: () -> Void = {}
    /// The microphone or ⇧⌘D: starts the dictation, or stops it.
    var dictate: () -> Void = {}
    /// The button under a dictation's error: Réglages Système or Clés API.
    var openDictationIssue: (DictationIssue.Action) -> Void = { _ in }
}

// MARK: - Chips

/// A file going with the message: its thumbnail or icon, its name (an image's size after it, as
/// in Claude Code), ✕ to take it back. A click on an image shows it whole.
struct AttachmentChip: View {
    let attachment: ChatAttachment
    let onRemove: () -> Void

    @State private var isPreviewing = false

    var body: some View {
        HStack(spacing: 8) {
            Button {
                if attachment.kind == .image { isPreviewing = true }
            } label: {
                HStack(spacing: 8) {
                    if attachment.kind == .image {
                        AttachmentThumbnail(path: attachment.path)
                    } else {
                        Image(systemName: "doc")
                            .font(.system(size: 12))
                            .foregroundStyle(Palette.ink3)
                            .frame(width: 16)
                            .padding(.leading, 4)
                            .accessibilityHidden(true)
                    }
                    Text(attachment.name)
                        .font(.system(size: 12, design: .monospaced))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .frame(maxWidth: 260, alignment: .leading)
                        .fixedSize(horizontal: true, vertical: false)
                    if let size = imageSize {
                        Text(size)
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(Palette.ink3)
                            .fixedSize()
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(attachment.kind != .image)
            .help(attachment.kind == .image ? tr("Voir l’image") : attachment.path)
            .popover(isPresented: $isPreviewing, arrowEdge: .top) {
                AttachmentPreview(path: attachment.path, name: attachment.name)
            }
            ToolbarIconButton(label: tr("Retirer \(attachment.name)"), size: 20, radius: 5, action: onRemove) {
                Image(systemName: "xmark")
                    .font(.system(size: 9, weight: .bold))
                    .foregroundStyle(Palette.ink3)
            }
        }
        .padding(.leading, 4)
        .padding(.trailing, 6)
        .frame(height: 32)
        .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Palette.controlFill))
        .accessibilityElement(children: .contain)
        .accessibilityLabel(attachment.kind == .mention ? tr("Fichier mentionné : \(attachment.name)") : tr("Fichier joint : \(attachment.name)"))
    }

    /// « 1462×682 », in pixels.
    private var imageSize: String? {
        guard attachment.kind == .image,
              let rep = NSImageRep(contentsOfFile: attachment.path),
              rep.pixelsWide > 0, rep.pixelsHigh > 0
        else { return nil }
        return "\(rep.pixelsWide)×\(rep.pixelsHigh)"
    }
}

/// An image, whole, in a popover: at most 720 × 520 pt.
struct AttachmentPreview: View {
    let path: String
    let name: String

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            if let image = NSImage(contentsOfFile: path) {
                Image(nsImage: image)
                    .resizable()
                    .aspectRatio(contentMode: .fit)
                    .frame(maxWidth: 720, maxHeight: 520)
                    .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous))
                    .accessibilityLabel(name)
            } else {
                Text(tr("Image introuvable."))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
            }
            Text(name)
                .font(.system(size: 11, design: .monospaced))
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
                .truncationMode(.middle)
        }
        .padding(Theme.Space.s3)
    }
}

/// `side` pt of the image, or a neutral tile while it is read or when it cannot be (the
/// previews). Read off the main thread: a pasted screenshot takes up to 80 ms.
struct AttachmentThumbnail: View {
    let path: String
    var side: CGFloat = 24
    var radius: CGFloat = 5

    @Environment(\.chatStaticRendering) private var isStatic
    /// The thumbnail read for `path`: redraws the view once it is there.
    @State private var loaded: (path: String, image: NSImage)?

    private var image: NSImage? {
        // A still picture has no time to wait: read there and then.
        if isStatic { return ImageThumbnails.image(path, side: side) }
        return ImageThumbnails.cached(path, side: side) ?? (loaded?.path == path ? loaded?.image : nil)
    }

    var body: some View {
        Group {
            if let image {
                Image(nsImage: image)
                    .resizable()
                    .aspectRatio(contentMode: .fill)
            } else {
                LinearGradient(
                    colors: [Color(white: 0.24), Color(white: 0.15)],
                    startPoint: .top, endPoint: .bottom
                )
            }
        }
        .frame(width: side, height: side)
        .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: radius, style: .continuous).strokeBorder(Palette.line, lineWidth: 1))
        .accessibilityHidden(true)
        .task(id: path) {
            guard !isStatic, ImageThumbnails.cached(path, side: side) == nil else { return }
            let path = path
            if let image = await ImageThumbnails.load(path, side: side) { loaded = (path, image) }
        }
    }
}

/// Small pictures of image files, made once per file and size: Image I/O reads a reduced
/// image without decoding the whole one. A file that cannot be read is not tried again.
@MainActor
enum ImageThumbnails {
    private static let cache = NSCache<NSString, NSImage>()
    private static var unreadable: Set<String> = []

    private static func key(_ path: String, _ side: CGFloat) -> String { "\(path)#\(Int(side))" }

    /// Only what is already made: nothing read here.
    static func cached(_ path: String, side: CGFloat) -> NSImage? {
        cache.object(forKey: key(path, side) as NSString)
    }

    /// Read off the main thread, then kept.
    static func load(_ path: String, side: CGFloat) async -> NSImage? {
        let key = key(path, side)
        if let hit = cache.object(forKey: key as NSString) { return hit }
        if unreadable.contains(key) { return nil }
        let pixels = Int(side * 6)
        let cgImage = await Task.detached(priority: .userInitiated) { thumbnail(path, pixels: pixels) }.value
        return keep(cgImage, for: key)
    }

    /// Read on the spot, for still pictures (the previews).
    static func image(_ path: String, side: CGFloat) -> NSImage? {
        let key = key(path, side)
        if let hit = cache.object(forKey: key as NSString) { return hit }
        if unreadable.contains(key) { return nil }
        return keep(thumbnail(path, pixels: Int(side * 6)), for: key)
    }

    private static func keep(_ cgImage: CGImage?, for key: String) -> NSImage? {
        guard let cgImage else {
            unreadable.insert(key)
            return nil
        }
        let image = NSImage(cgImage: cgImage, size: .zero)
        cache.setObject(image, forKey: key as NSString)
        return image
    }

    nonisolated private static func thumbnail(_ path: String, pixels: Int) -> CGImage? {
        guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil) else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            // Retina, and the short side filled.
            kCGImageSourceThumbnailMaxPixelSize: pixels,
        ]
        return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
    }
}

/// An image of a message, as Claude Code shows it: its thumbnail, « image.png », « 735×112 »;
/// a click shows it whole.
struct ChatImageChip: View {
    let path: String
    let name: String
    let sizeLabel: String?

    @State private var isPreviewing = false

    var body: some View {
        Button {
            isPreviewing = true
        } label: {
            HStack(spacing: 6) {
                AttachmentThumbnail(path: path, side: 18, radius: 4)
                Text(name)
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .frame(maxWidth: 220, alignment: .leading)
                    .fixedSize(horizontal: true, vertical: false)
                if let sizeLabel {
                    Text(sizeLabel)
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(Palette.ink3)
                        .fixedSize()
                }
            }
            .padding(.leading, 4)
            .padding(.trailing, 8)
            .settlesSmallText()
            .frame(height: 26)
            .background(RoundedRectangle(cornerRadius: 7, style: .continuous).fill(Palette.panel.opacity(0.7)))
            .overlay(RoundedRectangle(cornerRadius: 7, style: .continuous).strokeBorder(Palette.line, lineWidth: 1))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(tr("Voir l’image"))
        .popover(isPresented: $isPreviewing, arrowEdge: .bottom) {
            AttachmentPreview(path: path, name: name)
        }
        .accessibilityLabel(sizeLabel.map { tr("Image \(name), \($0)") } ?? tr("Image \(name)"))
        .accessibilityHint(tr("Voir l’image"))
    }
}

/// A file of a user's message, other than an image: its name; a click opens it.
struct ChatFileChip: View {
    let path: String
    let name: String

    var body: some View {
        Button {
            NSWorkspace.shared.open(URL(fileURLWithPath: path))
        } label: {
            HStack(spacing: 6) {
                Image(systemName: "doc")
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .frame(width: 18)
                Text(name)
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .frame(maxWidth: 220, alignment: .leading)
                    .fixedSize(horizontal: true, vertical: false)
            }
            .padding(.leading, 4)
            .padding(.trailing, 8)
            .settlesSmallText()
            .frame(height: 26)
            .background(RoundedRectangle(cornerRadius: 7, style: .continuous).fill(Palette.panel.opacity(0.7)))
            .overlay(RoundedRectangle(cornerRadius: 7, style: .continuous).strokeBorder(Palette.line, lineWidth: 1))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(path)
        .contextMenu {
            Button(tr("Ouvrir")) { NSWorkspace.shared.open(URL(fileURLWithPath: path)) }
            Button(tr("Afficher dans le Finder")) {
                NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
            }
        }
        .accessibilityLabel(tr("Fichier joint : \(name)"))
        .accessibilityHint(tr("Ouvrir"))
    }
}

// MARK: - Toolbar

/// A square button of the composer's toolbar (paperclip, `@`, `/`, ✕): transparent, `fill`
/// when hovered or when its list is open.
struct ToolbarIconButton<Label: View>: View {
    let label: String
    var size: CGFloat = 28
    var radius: CGFloat = 7
    var isOn = false
    var isEnabled = true
    let action: () -> Void
    @ViewBuilder var content: Label

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            content
                .frame(width: size, height: size)
                .background(
                    RoundedRectangle(cornerRadius: radius, style: .continuous)
                        .fill(isOn ? Palette.controlFillHover : (isHovered && isEnabled ? Palette.controlFill : .clear))
                )
                .contentShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
        }
        .buttonStyle(.plain)
        .disabled(!isEnabled)
        .opacity(isEnabled ? 1 : 0.45)
        .onHover { isHovered = $0 }
        .help(label)
        .accessibilityLabel(label)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// « Opus 5.5 ⌄ », « Effort élevé ⌄ »: what the session uses, its list on a click.
struct ToolbarMenuButton: View {
    /// How much of the effort shows: « Effort élevé », « Élevé », or its bars.
    enum Style { case title, level, bars }

    let title: String
    var style = Style.title
    /// The effort, for the two shorter styles.
    var level: ChatEffortOption? = nil
    var ranks = 5
    let help: String
    var isOn = false
    /// Picked, not sent yet.
    var isPending = false
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 4) {
                if style == .bars, let level {
                    EffortBars(rank: Int(level.rank), ranks: ranks, color: isPending ? Palette.run : Palette.ink2)
                } else {
                    Text(style == .level ? level?.label ?? title : title)
                        .lineLimit(1)
                }
                Image(systemName: "chevron.down")
                    .font(.system(size: 8, weight: .bold))
                    .accessibilityHidden(true)
            }
            .font(.system(size: 12))
            .foregroundStyle(isPending ? Palette.run : Palette.ink2)
            .padding(.horizontal, 8)
            .settlesSmallText()
            .frame(height: 28)
            .background(
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .fill(isOn ? Palette.controlFillHover : (isHovered ? Palette.controlFill : .clear))
            )
            .contentShape(RoundedRectangle(cornerRadius: 7, style: .continuous))
            .fixedSize()
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        // Not over its own list once open.
        .help(isOn ? "" : style == .title ? help : "\(title)\n\(help)")
        .accessibilityLabel(title)
        .accessibilityHint(help)
    }
}

/// An effort among the others: as many bars filled as its rank.
private struct EffortBars: View {
    let rank: Int
    let ranks: Int
    var color = Palette.ink2

    var body: some View {
        HStack(spacing: 2) {
            ForEach(1...max(1, ranks), id: \.self) { bar in
                RoundedRectangle(cornerRadius: 1)
                    .fill(bar <= rank ? color : Palette.controlFillHover)
                    .frame(width: 3, height: 10)
            }
        }
        .accessibilityHidden(true)
    }
}

// MARK: - Lists

/// The list above the composer: files for `@` (the projects first when none is chosen), commands
/// for `/`, the models, the effort. ↑↓ move (the effort too, with ←→), ↩ or Tab choose, Échap
/// closes; a click chooses too.
struct ChatPopupList: View {
    let popup: ChatPopup
    let tools: ChatComposerTools
    let actions: ChatComposerActions

    @Environment(\.chatStaticRendering) private var isStatic

    private var info: ChatComposerInfo? { tools.info }

    private func onChoose(_ index: Int) { actions.choose(index) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            switch popup.kind {
            case .files: files
            case .commands: commands
            case .projects: projects
            case .model: models
            case .effort: effort
            }
        }
        .padding(6)
        // Narrower than that only when the composer is.
        .frame(maxWidth: width, alignment: .leading)
        .windowOverlay(radius: DropdownStyle.radius)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(accessibilityTitle)
    }

    private var width: CGFloat {
        switch popup.kind {
        case .files, .commands: 420
        case .projects: 320
        case .model, .effort: 300
        }
    }

    private var accessibilityTitle: String {
        switch popup.kind {
        case .files: tr("Fichiers du projet")
        case .commands: tr("Commandes")
        case .projects: tr("Projet où chercher le fichier")
        case .model: tr("Modèle")
        case .effort: tr("Effort")
        }
    }

    // MARK: Files

    @ViewBuilder
    private var files: some View {
        if popup.files.isEmpty {
            emptyRow(popup.hasLoaded ? (popup.query.isEmpty ? tr("Aucun fichier dans le projet") : tr("Aucun fichier pour « \(popup.query) »")) : nil)
        } else {
            ForEach(visible(popup.files), id: \.offset) { index, file in
                PopupRow(isSelected: index == popup.selected, isEnabled: true, action: { onChoose(index) }) {
                    HStack(spacing: 10) {
                        Image(systemName: "doc")
                            .font(.system(size: 12))
                            .foregroundStyle(Palette.ink3)
                            .frame(width: 14)
                            .accessibilityHidden(true)
                        Text(file.name)
                            .font(.system(size: 13, design: .monospaced))
                            .foregroundStyle(Palette.ink)
                            .lineLimit(1)
                            .layoutPriority(1)
                        Spacer(minLength: 8)
                        Text(file.dir)
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(Palette.ink3)
                            .lineLimit(1)
                            .truncationMode(.head)
                    }
                }
                .help(file.path)
                .accessibilityLabel(file.path)
            }
        }
    }

    // MARK: Commands

    @ViewBuilder
    private var commands: some View {
        if popup.commands.isEmpty {
            emptyRow(popup.hasLoaded ? tr("Aucune commande pour « /\(popup.query) »") : nil)
        } else {
            ForEach(visible(popup.commands), id: \.offset) { index, command in
                let available = command.unavailable == nil
                PopupRow(isSelected: index == popup.selected && available, isEnabled: available, action: { onChoose(index) }) {
                    HStack(alignment: .firstTextBaseline, spacing: 12) {
                        Text(command.name)
                            .font(.system(size: 13, design: .monospaced))
                            .foregroundStyle(Palette.ink)
                            .lineLimit(1)
                            .truncationMode(.tail)
                            .frame(width: 128, alignment: .leading)
                        Text(command.detail)
                            .font(.system(size: 12))
                            .foregroundStyle(Palette.ink3)
                            .lineLimit(1)
                            .truncationMode(.tail)
                            .frame(maxWidth: .infinity, alignment: .leading)
                        if !available {
                            Text(tr("dans l’éditeur"))
                                .font(.system(size: 11))
                                .foregroundStyle(Palette.ink3)
                                .fixedSize()
                        }
                    }
                }
                .help(command.unavailable ?? command.detail)
                .accessibilityLabel(command.name)
                .accessibilityValue(command.unavailable ?? command.detail)
            }
        }
    }

    /// Eight rows at most, the selected one among them.
    private func visible<Row>(_ rows: [Row]) -> ArraySlice<EnumeratedSequence<[Row]>.Element> {
        let all = Array(rows.enumerated())
        let first = min(max(0, popup.selected - 5), max(0, all.count - 8))
        return all[first..<min(all.count, first + 8)]
    }

    // MARK: Projects

    /// `@` without a project: where to look for the file.
    @ViewBuilder
    private var projects: some View {
        PopupLabel(text: tr("Projet où chercher le fichier"))
        if popup.projects.isEmpty {
            emptyRow(tr("Aucun projet"))
        }
        ForEach(visible(popup.projects), id: \.offset) { index, project in
            PopupRow(isSelected: index == popup.selected, isEnabled: true, action: { onChoose(index) }) {
                HStack(spacing: 10) {
                    Image(systemName: "folder")
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                        .frame(width: 14)
                        .accessibilityHidden(true)
                    Text(project.name)
                        .font(.system(size: 13))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                        .layoutPriority(1)
                    Spacer(minLength: 8)
                    Text(project.client ?? "")
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                        .lineLimit(1)
                }
            }
        }
    }

    // MARK: Model and effort

    /// Taller than that, the models scroll.
    private static let maxModelsHeight: CGFloat = 380

    /// The models; a click or ↩ picks one and closes the list.
    @ViewBuilder
    private var models: some View {
        if isStatic {
            modelRows
        } else {
            ScrollViewReader { proxy in
                ScrollView { modelRows }
                    .scrollBounceBehavior(.basedOnSize)
                    .frame(maxHeight: Self.maxModelsHeight)
                    .fixedSize(horizontal: false, vertical: true)
                    .onChange(of: popup.selected, initial: true) { _, index in proxy.scrollTo(index) }
            }
        }
        PopupNote(text: tools.choiceHelp)
    }

    /// Those of the subscription, then of each key, under its name.
    private var modelRows: some View {
        // The rows ↩ chooses among: a key saved meanwhile does not move them.
        let offered = popup.models.isEmpty ? tools.offeredModels : popup.models
        return VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(offered.enumerated()), id: \.offset) { index, model in
                if let section = model.section, index == 0 || offered[index - 1].section != section {
                    PopupLabel(text: section)
                        .padding(.top, index == 0 ? 0 : 4)
                }
                modelRow(model, at: index)
                    .id(index)
            }
        }
    }

    private func modelRow(_ model: ChatModelOption, at index: Int) -> some View {
        let canChoose = tools.canChooseModel
        let current = model == tools.currentModel
        return PopupRow(
            isSelected: canChoose ? index == popup.selected : current, isEnabled: canChoose,
            action: { onChoose(index) }
        ) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(model.label)
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                Spacer(minLength: 8)
                Text(model.detail)
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                CurrentMark(isCurrent: current)
            }
        }
        .accessibilityAddTraits(current ? .isSelected : [])
    }

    /// The effort from the lowest to the highest, then Ultracode; the list stays open.
    @ViewBuilder
    private var effort: some View {
        let canChoose = tools.canChooseModel
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(tr("Effort"))
                    .foregroundStyle(Palette.ink)
                Spacer(minLength: 8)
                Text(tools.effort?.label ?? tr("par défaut"))
                    .foregroundStyle(tools.choice.effort == nil ? Palette.ink2 : Palette.run)
            }
            .font(.system(size: 13))
            .accessibilityHidden(true)
            EffortSlider(efforts: info?.efforts ?? [], level: tools.effort?.level, onPick: actions.pickEffort)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .opacity(canChoose ? 1 : 0.6)
        .disabled(!canChoose)
        PopupRule()
        HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 1) {
                Text(verbatim: "Ultracode")
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink)
                Text(tr("Des agents en parallèle à chaque tâche"))
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 8)
            SettingsSwitch(label: "Ultracode", isOn: tools.ultracode, onChange: actions.pickUltracode)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
        .opacity(canChoose ? 1 : 0.6)
        .disabled(!canChoose)
        PopupNote(text: tools.choiceHelp)
    }

    @ViewBuilder
    private func emptyRow(_ text: String?) -> some View {
        HStack(spacing: 8) {
            if let text {
                Text(text)
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
            } else {
                BusyIndicator(size: 11)
                Text(tr("Lecture…"))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
    }
}

/// A row of a list: 7 × 10, radius 8, `sel` when chosen by the keyboard, `hover` under the
/// pointer.
struct PopupRow<Content: View>: View {
    let isSelected: Bool
    let isEnabled: Bool
    let action: () -> Void
    @ViewBuilder var content: Content

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            content
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .fill(isSelected ? Palette.controlFill : (isHovered && isEnabled ? Palette.hover : .clear))
                )
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        // Rows that cannot be chosen stay readable (the current model is one of them).
        .allowsHitTesting(isEnabled)
        .opacity(isEnabled || isSelected ? 1 : 0.6)
        .onHover { isHovered = $0 }
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }
}

/// ✓ on the session's current model or effort.
private struct CurrentMark: View {
    let isCurrent: Bool

    var body: some View {
        Image(systemName: "checkmark")
            .font(.system(size: 10, weight: .semibold))
            .foregroundStyle(Palette.ink2)
            .opacity(isCurrent ? 1 : 0)
            .accessibilityHidden(true)
    }
}

/// A small heading over a list's rows.
private struct PopupLabel: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.system(size: 11, weight: .medium))
            .foregroundStyle(Palette.ink3)
            .padding(.horizontal, 10)
            .padding(.top, 6)
            .padding(.bottom, 4)
            .accessibilityAddTraits(.isHeader)
    }
}

private struct PopupRule: View {
    var body: some View {
        Rectangle().fill(Palette.line).frame(height: 1)
            .padding(.horizontal, 4)
            .padding(.vertical, 4)
    }
}

/// The effort, from the lowest to the highest: a track with a stop for each, dragged or clicked.
private struct EffortSlider: View {
    let efforts: [ChatEffortOption]
    let level: String?
    let onPick: (String) -> Void

    private static let thumb: CGFloat = 16

    private var index: Int? { efforts.firstIndex { $0.level == level } }

    var body: some View {
        GeometryReader { proxy in
            let room = max(1, proxy.size.width - Self.thumb)
            let step = room / CGFloat(max(1, efforts.count - 1))
            ZStack(alignment: .leading) {
                Capsule().fill(Palette.controlFillHover)
                    .frame(height: 4)
                    .padding(.horizontal, Self.thumb / 2 - 2)
                if let index {
                    Capsule().fill(Palette.run)
                        .frame(width: CGFloat(index) * step + 4, height: 4)
                        .padding(.leading, Self.thumb / 2 - 2)
                }
                ForEach(efforts.indices, id: \.self) { stop in
                    Circle()
                        .fill(stop <= (index ?? -1) ? Palette.run : Palette.ink3)
                        .frame(width: 4, height: 4)
                        .offset(x: Self.thumb / 2 - 2 + CGFloat(stop) * step)
                }
                if let index {
                    Circle()
                        .fill(Color.white)
                        .overlay(Circle().strokeBorder(Color.black.opacity(0.16), lineWidth: 0.5))
                        .shadow(color: .black.opacity(0.18), radius: 1.5, y: 0.5)
                        .frame(width: Self.thumb, height: Self.thumb)
                        .offset(x: CGFloat(index) * step)
                }
            }
            .frame(maxHeight: .infinity)
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 0).onChanged { value in
                    guard !efforts.isEmpty else { return }
                    let stop = Int(((value.location.x - Self.thumb / 2) / step).rounded())
                    let picked = min(max(0, stop), efforts.count - 1)
                    if picked != index { onPick(efforts[picked].level) }
                }
            )
        }
        .frame(height: 20)
        .accessibilityElement()
        .accessibilityLabel(tr("Effort"))
        .accessibilityValue(index.map { efforts[$0].label } ?? tr("par défaut"))
        .accessibilityAdjustableAction { direction in
            let next = (index ?? 0) + (direction == .increment ? 1 : -1)
            if efforts.indices.contains(next) { onPick(efforts[next].level) }
        }
    }
}

/// How the choice goes, or why a list cannot be chosen from here, under it.
private struct PopupNote: View {
    let text: String

    var body: some View {
        if !text.isEmpty {
            // No line break inside « /model ».
            Text(text.replacingOccurrences(of: "/", with: "/\u{2060}"))
                .font(.system(size: 11))
                .lineSpacing(Theme.LineSpacing.small)
                .foregroundStyle(Palette.ink3)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, 10)
                .padding(.top, 8)
                .padding(.bottom, 6)
                .frame(maxWidth: .infinity, alignment: .leading)
                .overlay(alignment: .top) {
                    Rectangle().fill(Palette.line).frame(height: 1).padding(.horizontal, 4).padding(.top, 3)
                }
        }
    }
}

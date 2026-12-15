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
    /// `/`: the commands.
    case commands
    case model
    case effort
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
    /// The rows were read for `query` at least once.
    var hasLoaded = false
    var selected = 0

    var rowCount: Int {
        switch kind {
        case .files: files.count
        case .commands: commands.count
        case .model, .effort: 0
        }
    }

    /// A row ↩ can choose (a command the route cannot carry cannot be).
    func isChoosable(_ index: Int) -> Bool {
        switch kind {
        case .files: files.indices.contains(index)
        case .commands: commands.indices.contains(index) && commands[index].unavailable == nil
        case .model, .effort: false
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
    var popup: ChatPopup?
    /// `@`, `/` and joined files are possible (a project is known).
    var canAttach = true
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
    var attach: ([URL]) -> Void = { _ in }
    var removeAttachment: (UUID) -> Void = { _ in }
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
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 4) {
                if style == .bars, let level {
                    EffortBars(rank: Int(level.rank), ranks: ranks)
                } else {
                    Text(style == .level ? level?.label ?? title : title)
                        .lineLimit(1)
                }
                Image(systemName: "chevron.down")
                    .font(.system(size: 8, weight: .bold))
                    .accessibilityHidden(true)
            }
            .font(.system(size: 12))
            .foregroundStyle(Palette.ink2)
            .padding(.horizontal, 8)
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
        .help(style == .title ? help : "\(title)\n\(help)")
        .accessibilityLabel(title)
        .accessibilityHint(help)
    }
}

/// An effort among the others: as many bars filled as its rank.
private struct EffortBars: View {
    let rank: Int
    let ranks: Int

    var body: some View {
        HStack(spacing: 2) {
            ForEach(1...max(1, ranks), id: \.self) { bar in
                RoundedRectangle(cornerRadius: 1)
                    .fill(bar <= rank ? Palette.ink2 : Palette.controlFillHover)
                    .frame(width: 3, height: 10)
            }
        }
        .accessibilityHidden(true)
    }
}

// MARK: - Lists

/// The list above the composer: files for `@`, commands for `/`, the model or the effort.
/// ↑↓ move, ↩ or Tab choose, Échap closes; a click chooses too.
struct ChatPopupList: View {
    let popup: ChatPopup
    let info: ChatComposerInfo?
    let onChoose: (Int) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            switch popup.kind {
            case .files: files
            case .commands: commands
            case .model: models
            case .effort: efforts
            }
        }
        .padding(6)
        // Narrower than that only when the composer is.
        .frame(maxWidth: width, alignment: .leading)
        .windowOverlay(radius: 12)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(accessibilityTitle)
    }

    private var width: CGFloat {
        switch popup.kind {
        case .files, .commands: 420
        case .model: 280
        case .effort: 240
        }
    }

    private var accessibilityTitle: String {
        switch popup.kind {
        case .files: tr("Fichiers du projet")
        case .commands: tr("Commandes")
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

    // MARK: Model and effort

    @ViewBuilder
    private var models: some View {
        ForEach(info?.models ?? [], id: \.alias) { model in
            let current = model.alias == info?.currentModelAlias
            PopupRow(isSelected: current, isEnabled: info?.modelAndEffort ?? false, action: {}) {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Text(model.label)
                        .font(.system(size: 13))
                        .foregroundStyle(Palette.ink)
                    Spacer(minLength: 8)
                    Text(model.detail)
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                    CurrentMark(isCurrent: current)
                }
            }
            .accessibilityAddTraits(current ? .isSelected : [])
        }
        PopupNote(text: info?.modelAndEffortHelp ?? "")
    }

    @ViewBuilder
    private var efforts: some View {
        let ranks = info?.efforts.count ?? 5
        ForEach(info?.efforts ?? [], id: \.level) { effort in
            let current = effort.level == info?.currentEffort
            PopupRow(isSelected: current, isEnabled: info?.modelAndEffort ?? false, action: {}) {
                HStack(spacing: 10) {
                    Text(effort.label)
                        .font(.system(size: 13))
                        .foregroundStyle(Palette.ink)
                    Spacer(minLength: 8)
                    EffortBars(rank: Int(effort.rank), ranks: ranks)
                    CurrentMark(isCurrent: current)
                }
            }
            .accessibilityAddTraits(current ? .isSelected : [])
        }
        PopupNote(text: info?.modelAndEffortHelp ?? "")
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

/// Why a list cannot be chosen from here, under it.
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

extension ChatComposerInfo {
    /// « Opus 5.5 », or « Modèle » when the session does not tell (a new one).
    var modelTitle: String { currentModel ?? tr("Modèle") }

    /// « Effort élevé », or « Effort ».
    var effortTitle: String {
        guard let effort = shownEffort else { return tr("Effort") }
        return tr("Effort \(effort.label.lowercased())")
    }

    /// The session's effort, when it is one of the list's.
    var shownEffort: ChatEffortOption? { efforts.first { $0.level == currentEffort } }
}

import AppKit
import MiradorCore
import SwiftUI

/// « Images et liens », at the right of the thread: what Claude showed in the conversation (the
/// addresses in his answers, the images he named, looked at or made), in the order sent, read
/// by the core from the transcript. Tout, Images or Liens; a click shows the image or opens
/// the link (its menu goes to the message). Folds away with its button, and stays as the user
/// left it.
struct ChatLinksPanel: View {
    let links: ConversationLinksView?
    let filter: ChatLinkFilter
    let onFilter: (ChatLinkFilter) -> Void
    let onSelect: (ChatLinkView) -> Void
    let onClose: () -> Void

    @Environment(\.chatStaticRendering) private var isStatic
    @Environment(\.chatSpeaker) private var speaker

    static var width: CGFloat { ChatPanelSize.linksWidth }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    Text(tr("Images et liens"))
                        .font(.system(size: 13, weight: .medium))
                        .foregroundStyle(Palette.ink)
                        .accessibilityAddTraits(.isHeader)
                    Spacer(minLength: 0)
                    ToolbarIconButton(label: tr("Replier le panneau"), size: 24, radius: 6, action: onClose) {
                        Image(systemName: "sidebar.right")
                            .font(.system(size: 13))
                            .foregroundStyle(Palette.ink2)
                    }
                }
                LinkFilterControl(filter: filter, links: links, onFilter: onFilter)
            }
            .padding(.horizontal, 16)
            .padding(.top, 14)
            .padding(.bottom, 10)

            list
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        }
        .frame(width: Self.width)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Images et liens"))
    }

    private var shown: [ChatLinkView] {
        guard let links else { return [] }
        return links.items.filter { link in
            switch filter {
            case .all: true
            case .files: link.kind != .link
            case .links: link.kind == .link
            }
        }
    }

    @ViewBuilder
    private var list: some View {
        if links == nil {
            HStack(spacing: 8) {
                BusyIndicator()
                Text(tr("Lecture de la conversation…"))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
            }
            .padding(.horizontal, 16)
            .padding(.top, 8)
        } else if shown.isEmpty {
            Text(emptyText)
                .font(.system(size: 12))
                .lineSpacing(Theme.LineSpacing.small)
                .foregroundStyle(Palette.ink3)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, 16)
                .padding(.top, 8)
        } else if isStatic {
            Color.clear
                .overlay(alignment: .top) { rows.fixedSize(horizontal: false, vertical: true) }
                .clipped()
        } else {
            ScrollView {
                rows
            }
            .scrollIndicators(.automatic)
            .defaultScrollAnchor(.bottom, for: .initialOffset)
        }
    }

    private var rows: some View {
        LazyVStack(alignment: .leading, spacing: 0) {
            ForEach(Array(shown.enumerated()), id: \.offset) { _, link in
                LinkRow(link: link) { onSelect(link) }
            }
        }
        .padding(.horizontal, 8)
        .padding(.bottom, 12)
    }

    private var emptyText: String {
        switch filter {
        case .all: tr("Rien pour l’instant : les liens et les images que \(speaker) montre s’affichent ici.")
        case .files: tr("Aucune image pour l’instant.")
        case .links: tr("Aucun lien pour l’instant.")
        }
    }
}

/// Tout · Images · Liens, on `fill`; the chosen one raised, sliding to the next one chosen.
private struct LinkFilterControl: View {
    let filter: ChatLinkFilter
    let links: ConversationLinksView?
    let onFilter: (ChatLinkFilter) -> Void

    @Namespace private var raised
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        HStack(spacing: 0) {
            segment(.all, tr("Tout"), links?.total)
            segment(.files, tr("Images"), links?.files)
            segment(.links, tr("Liens"), links?.links)
        }
        .padding(2)
        .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Palette.controlFill))
        .animation(reduceMotion ? nil : Motion.segment, value: filter)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Filtre"))
    }

    private func segment(_ value: ChatLinkFilter, _ label: String, _ count: UInt32?) -> some View {
        let isOn = filter == value
        return Button {
            onFilter(value)
        } label: {
            Text(label)
                .font(.system(size: 12, weight: isOn ? .medium : .regular))
                .foregroundStyle(isOn ? Palette.ink : Palette.ink2)
                .frame(maxWidth: .infinity)
                .settlesSmallText()
                .frame(height: 24)
                .background {
                    if isOn {
                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                            .fill(Palette.panel)
                            .shadow(color: .black.opacity(0.08), radius: 1, y: 0.5)
                            .matchedGeometryEffect(id: "raised", in: raised)
                    }
                }
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(count.map { "\(label), \($0)" } ?? label)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// A link or an image: its icon (the image's thumbnail) on `sunken`, its name in mono, then
/// who sent it, what came of it and when. A click shows the image or opens the link; the menu
/// goes to its message, opens or copies it.
private struct LinkRow: View {
    let link: ChatLinkView
    let onSelect: () -> Void

    @State private var isHovered = false
    @State private var isPreviewing = false

    var body: some View {
        Button(action: activate) {
            HStack(alignment: .top, spacing: 10) {
                if let imagePath {
                    AttachmentThumbnail(path: imagePath, side: 28, radius: 6)
                } else {
                    Image(systemName: icon)
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink2)
                        .frame(width: 28, height: 28)
                        .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous)))
                        .accessibilityHidden(true)
                }
                VStack(alignment: .leading, spacing: 1) {
                    Text(link.name)
                        .font(.system(size: 12, design: .monospaced))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    HStack(spacing: 6) {
                        Text(link.senderLabel)
                            .foregroundStyle(link.sender == .user ? Palette.ink : Palette.ink2)
                        Text(link.label)
                            .foregroundStyle(Palette.ink3)
                            .lineLimit(1)
                        Spacer(minLength: 4)
                        Text(link.time)
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(Palette.ink3)
                    }
                    .font(.system(size: 11))
                }
            }
            .padding(8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(isHovered ? Palette.hover : .clear)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(link.target)
        .popover(isPresented: $isPreviewing, arrowEdge: .leading) {
            if let imagePath {
                AttachmentPreview(path: imagePath, name: link.name)
            }
        }
        .contextMenu {
            Button(tr("Afficher dans la conversation"), action: onSelect)
            if let target = openURL {
                Button(link.kind == .link ? tr("Ouvrir le lien") : tr("Ouvrir")) { NSWorkspace.shared.open(target) }
                if target.isFileURL {
                    Button(tr("Afficher dans le Finder")) { NSWorkspace.shared.activateFileViewerSelecting([target]) }
                }
            }
            Button(link.kind == .link ? tr("Copier le lien") : tr("Copier le chemin")) {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(link.open ?? link.target, forType: .string)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(link.name), \(link.senderLabel), \(link.label), \(link.time)")
        .accessibilityHint(imagePath != nil ? tr("Voir l’image") : openURL != nil ? tr("Ouvrir le lien") : tr("Afficher le message"))
        .accessibilityAddTraits(.isButton)
    }

    private var icon: String {
        switch link.kind {
        case .link: "link"
        case .image: "photo"
        case .file: "doc"
        }
    }

    /// An image shows itself; a link opens; anything else (a file gone) goes to its message.
    private func activate() {
        if imagePath != nil {
            isPreviewing = true
        } else if let url = openURL, !url.isFileURL {
            NSWorkspace.shared.open(url)
        } else {
            onSelect()
        }
    }

    /// The image's file, when it is still there.
    private var imagePath: String? {
        guard link.kind == .image, let url = openURL, url.isFileURL else { return nil }
        return url.path
    }

    /// The page, or the file (only when it is still there).
    private var openURL: URL? {
        guard let open = link.open, !open.isEmpty else { return nil }
        if open.hasPrefix("/") {
            return FileManager.default.fileExists(atPath: open) ? URL(fileURLWithPath: open) : nil
        }
        guard let url = URL(string: open), let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https" else {
            return nil
        }
        return url
    }
}

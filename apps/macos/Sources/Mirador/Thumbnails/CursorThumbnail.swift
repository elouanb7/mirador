import SwiftUI

/// The live picture of a workspace's Cursor window (Réglages › « Vignettes en direct »). A click
/// brings that window to the front (« Ouvrir dans Cursor »). Nothing at all when the setting is
/// off or no window shows the workspace: the card or page keeps its usual layout.
struct CursorThumbnail: View {
    enum Style {
        /// Inside a workspace card: full width, small corners.
        case card
        /// At the top of a workspace's page: a larger picture with its caption.
        case page
    }

    let workspaceId: Int64
    var style: Style = .card

    private var service: ThumbnailService { .shared }

    var body: some View {
        if service.isEnabled, let thumbnail = service.thumbnails[workspaceId] {
            switch style {
            case .card:
                picture(thumbnail, radius: Theme.Radius.md)
            case .page:
                VStack(alignment: .leading, spacing: Theme.Space.s2) {
                    picture(thumbnail, radius: Theme.Radius.lg)
                        .frame(maxWidth: 520)
                        .cardShadow()
                    Text(caption(thumbnail))
                        .font(.calloutText)
                        .foregroundStyle(Palette.ink3)
                }
            }
        }
    }

    /// « Fenêtre Cursor en direct… », naming the folder when the window shows one folder of the
    /// workspace opened alone.
    private func caption(_ thumbnail: ThumbnailService.Thumbnail) -> String {
        if let folder = thumbnail.folderAloneName {
            return tr("Fenêtre \(thumbnail.editorName) de \(folder), ouvert seul, en direct, rafraîchie toutes les 2 s.")
        }
        return tr("Fenêtre \(thumbnail.editorName) en direct, rafraîchie toutes les 2 s.")
    }

    /// Every card's picture has this shape, whatever its window's: the tiles of a row keep
    /// their captions on one line. The window fills it from its top (title bar, tabs).
    static let cardAspectRatio: CGFloat = 16 / 10

    private func picture(_ thumbnail: ThumbnailService.Thumbnail, radius: CGFloat) -> some View {
        ThumbnailButton(
            image: thumbnail.image,
            aspectRatio: style == .card ? Self.cardAspectRatio : thumbnail.aspectRatio,
            radius: radius,
            showsLabel: style == .page,
            editorName: thumbnail.editorName,
            folderAlone: thumbnail.folderAloneName
        ) {
            service.open(workspaceId: workspaceId)
        }
    }
}

/// The picture as a button: a `line` stroke at rest, « Ouvrir dans Cursor » in a capsule under
/// the pointer (always on the page).
private struct ThumbnailButton: View {
    let image: CGImage
    let aspectRatio: CGFloat
    let radius: CGFloat
    let showsLabel: Bool
    /// « Cursor », « Windsurf ».
    let editorName: String
    /// The folder the window shows alone (« nord-connect »), marked on the picture.
    var folderAlone: String?
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        Color.clear
            .frame(maxWidth: .infinity)
            .aspectRatio(aspectRatio, contentMode: .fit)
            .overlay(alignment: .top) {
                Image(decorative: image, scale: 2)
                    .resizable()
                    .interpolation(.medium)
                    .aspectRatio(contentMode: .fill)
            }
            .clipShape(shape)
            .overlay(shape.strokeBorder(Palette.line, lineWidth: 0.5))
            .overlay(alignment: .bottomLeading) {
                // The window is that folder's, not the whole workspace's.
                if let folderAlone {
                    Label(folderAlone, systemImage: "folder")
                        .font(.captionText)
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                        .padding(.horizontal, 9)
                        .frame(height: Theme.Size.controlSm)
                        .background(Capsule().fill(Palette.overlay))
                        .overlay(Capsule().strokeBorder(Palette.line, lineWidth: 0.5))
                        .padding(6)
                }
            }
            .overlay(alignment: .bottomTrailing) {
                if showsLabel || isHovered {
                    Label(tr("Ouvrir dans \(editorName)"), systemImage: "arrow.up.forward.app")
                        .font(.captionText)
                        .foregroundStyle(Palette.ink)
                        .padding(.horizontal, 9)
                        .frame(height: Theme.Size.controlSm)
                        .background(Capsule().fill(Palette.overlay))
                        .overlay(Capsule().strokeBorder(Palette.line, lineWidth: 0.5))
                        .padding(6)
                        .transition(.opacity)
                }
            }
            .contentShape(shape)
            .onHover { isHovered = $0 }
            .animation(.easeOut(duration: 0.12), value: isHovered)
            // A tap, not a Button: inside a workspace card (itself a button) it wins over the
            // card's click, which opens the workspace's page.
            .onTapGesture(perform: action)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(folderAlone.map { tr("Fenêtre \(editorName) de \($0)") } ?? tr("Fenêtre \(editorName)"))
            .accessibilityHint(tr("Ouvrir dans \(editorName)"))
            .accessibilityAddTraits(.isButton)
            .accessibilityAction(.default, action)
            .help(tr("Ouvrir dans \(editorName)"))
    }
}

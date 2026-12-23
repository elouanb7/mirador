import MiradorCore
import SwiftUI

/// Where the thread stands: the rows in view, and the user's message the first one answers once
/// that message has scrolled out of view.
@MainActor
@Observable
final class ChatThreadPlace {
    /// The message to keep in sight; nil while it is in view itself, or when none was read.
    private(set) var pinned: ChatMessageView?
    /// The first row in view. Not observed: it changes at each row scrolled past.
    @ObservationIgnored private(set) var top: String?
    @ObservationIgnored private var visible: Set<String> = []
    /// How far the thread stands from its top, for the older messages.
    @ObservationIgnored var edge = ThreadTop()
    /// The mark at the top of the latest rows, and how far under the view's top it stands.
    static let latestMark = "latest-rows"
    @ObservationIgnored var latestTop: CGFloat = 0
    /// Where in the view the row last scrolled to stands.
    @ObservationIgnored var anchor = UnitPoint.top
    /// The rows' frames in the view, while an older page is read.
    @ObservationIgnored var frames: [String: CGRect] = [:]

    func update(visible ids: [String]? = nil, in items: [ChatThreadItem]) {
        if let ids { visible = Set(ids) }
        let first = items.firstIndex { visible.contains($0.id) }
        top = first.map { items[$0].id }
        var found: ChatMessageView?
        if let first, items[first].prompt == nil {
            found = items[..<first].last { $0.prompt != nil }?.prompt
        }
        if pinned != found { pinned = found }
    }

    /// The first of the latest rows, those drawn whether in view or not.
    @ObservationIgnored private var firstOfLatest: String?
    /// Counts the times `drawOlder` moved it, for the thread to draw again.
    private var draws = 0
    /// Taller together than the thread on the largest screens; no more, for a conversation to open
    /// at once.
    private static let latestHeight: CGFloat = 1300
    /// A page and more, not a whole day of work read page after page.
    private static let mostLatest = 80

    /// Where the latest rows start. It stays as messages arrive: a row that went to the lazy ones
    /// would be made again, its tools folded.
    func latest(in items: [ChatThreadItem]) -> Int {
        _ = draws
        if let index = items.firstIndex(where: { $0.id == firstOfLatest }) { return index }
        var index = items.count
        var height: CGFloat = 0
        while index > 0, height < Self.latestHeight {
            index -= 1
            height += items[index].leastHeight
        }
        firstOfLatest = index < items.count ? items[index].id : nil
        return index
    }

    /// A few more rows among those always drawn, out of view above; false when none is left. The
    /// height of the lazy ones is a guess that changes now and then: the thread jumped with it.
    func drawOlder(in items: [ChatThreadItem]) -> Bool {
        let index = latest(in: items)
        guard index > 0, items.count - index < Self.mostLatest else { return false }
        firstOfLatest = items[max(0, index - 4)].id
        draws += 1
        return true
    }

    /// The first row in view and its frame, to keep it there as older messages come above. Not
    /// the thread's first one: its tools may join those of the older page, under another id.
    func kept(in items: [ChatThreadItem], but anchor: String) -> (id: String, frame: CGRect)? {
        for item in items where !item.contains(anchor) {
            guard let frame = frames[item.id], frame.maxY > 0 else { continue }
            return (item.id, frame)
        }
        return nil
    }

    /// The user's message above (-1) or below (1) the first row in view.
    func prompt(_ delta: Int, in items: [ChatThreadItem]) -> String? {
        guard let top, let index = items.firstIndex(where: { $0.id == top }) else { return nil }
        return delta < 0
            ? items[..<index].last { $0.prompt != nil }?.id
            : items[(index + 1)...].first { $0.prompt != nil }?.id
    }
}

/// Less than a screen from the top; a thread of less than two screens.
struct ThreadTop: Equatable {
    var isNear = false
    var isShort = false
}

/// Go to the user's message above or below; `serial` tells two requests apart.
struct ChatPromptStep: Equatable {
    let delta: Int
    let serial: Int
}

/// The user's message kept at the top of the thread while its answer is read: a click goes back
/// to it, the arrows to the one before and the next one.
struct ChatPinnedPrompt: View {
    let message: ChatMessageView
    let onStep: (Int) -> Void

    @State private var isHovered = false

    var body: some View {
        HStack(spacing: 2) {
            Button { onStep(-1) } label: {
                Text(text)
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(tr("Revenir à cette demande"))
            .accessibilityLabel(tr("Demande : \(text)"))
            .accessibilityHint(tr("Revenir à cette demande"))
            ChatIconButton(label: tr("Demande précédente (⌥⌘↑)"), systemImage: "chevron.up", size: 24) { onStep(-1) }
            ChatIconButton(label: tr("Demande suivante (⌥⌘↓)"), systemImage: "chevron.down", size: 24) { onStep(1) }
        }
        .padding(.leading, 14)
        .padding(.trailing, 6)
        .frame(height: 36)
        .background {
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .fill(Palette.paper)
                .overlay(
                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                        .fill(isHovered ? Palette.controlFillHover : Palette.controlFill)
                )
                .shadow(color: .black.opacity(0.12), radius: 8, y: 3)
        }
        .onHover { isHovered = $0 }
    }

    /// Its first line, without its Markdown's marks; its images when it has no text.
    private var text: String {
        let line = message.text.split(whereSeparator: \.isNewline).first.map(String.init) ?? ""
        guard !line.isEmpty else { return message.images.map(\.name).joined(separator: ", ") }
        return String(ChatMarkdown.inline(line).characters)
    }
}

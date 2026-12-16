import MiradorCore
import SwiftUI

// An issue carried to another state, on the board and in the list: the card itself leaves its
// place and follows the pointer (the system's drag and drop only shows a translucent copy).

/// The issue being carried, where it is, and the frames it needs: those of the cards, of the
/// states they can be dropped on and of what scrolls, all in the surface's space.
@MainActor
@Observable
final class LinearDragState {
    nonisolated static let space = "linear-issues"

    /// The issue as it was picked up.
    struct Lifted {
        let issue: LinearIssueView
        let size: CGSize
    }

    private(set) var lifted: Lifted?
    /// Its id: the card that leaves its place only reads this one.
    private(set) var liftedId: String?
    /// The top left corner of the card in hand.
    private(set) var origin: CGPoint = .zero
    /// The state under the pointer, its own left out.
    private(set) var target: String?
    /// Near an edge: what scrolls moves that way (-1 or 1).
    private(set) var push = 0
    /// Let go: it flies to its place.
    private(set) var isSettling = false
    private(set) var isFading = false

    /// Each issue's card: the state it shows under, and its frame.
    @ObservationIgnored private var cards: [String: (column: String, frame: CGRect)] = [:]
    @ObservationIgnored var groups: [String: CGRect] = [:]
    /// Where the cards of a state show: those scrolled past it cannot be picked up.
    @ObservationIgnored var viewports: [String: CGRect] = [:]
    @ObservationIgnored var bounds: CGRect = .zero
    @ObservationIgnored private var grab: CGSize = .zero
    @ObservationIgnored private var pointer: CGPoint = .zero
    @ObservationIgnored private var start: CGRect = .zero

    /// The pointer went down there, then moved: picks up the card under it.
    func begin(at point: CGPoint, on board: LinearBoardView) -> Bool {
        guard lifted == nil,
              let (id, frame) = cards.first(where: { $0.value.frame.contains(point) }).map({ ($0.key, $0.value.frame) }),
              let issue = board.issue(id: id),
              viewports[issue.column]?.contains(point) ?? true
        else { return false }
        start = frame
        grab = CGSize(width: point.x - frame.minX, height: point.y - frame.minY)
        origin = frame.origin
        pointer = point
        isFading = false
        lifted = Lifted(issue: issue, size: frame.size)
        liftedId = id
        return true
    }

    func move(to point: CGPoint, along axis: Axis) {
        guard lifted != nil, !isSettling else { return }
        pointer = point
        origin = CGPoint(x: point.x - grab.width, y: point.y - grab.height)
        let (place, length) = axis == .horizontal ? (point.x, bounds.width) : (point.y, bounds.height)
        let next = place < Self.edge ? -1 : place > length - Self.edge ? 1 : 0
        if push != next { push = next }
        retarget()
    }

    /// The state under the pointer: it changes too when the states scroll under it.
    func retarget() {
        guard let lifted, !isSettling else { return }
        // In the page's margin, the state beside it.
        let margin = Theme.Space.s6 + 2
        let place = CGPoint(x: min(max(pointer.x, margin), max(margin, bounds.width - margin)), y: pointer.y)
        let under = groups.first { $0.value.contains(place) }?.key
        let next = under == lifted.issue.column ? nil : under
        if target != next { target = next }
    }

    /// Whether the issue's team has the state it is over.
    func accepts(_ key: String) -> Bool { lifted?.issue.columns.contains(key) ?? false }

    /// Let go. Returns where it goes, nil when it goes back.
    func drop() -> String? {
        guard lifted != nil, !isSettling else { return nil }
        let key = target.flatMap { accepts($0) ? $0 : nil }
        target = nil
        push = 0
        isSettling = true
        if key == nil { fly(to: start) }
        return key
    }

    /// Its card shows under that state.
    func shows(_ id: String, under column: String) -> Bool { cards[id]?.column == column }

    /// Asked to move: it lands on its card's new place, goes back to the one it had when nothing
    /// moved, or fades when its new place is out of sight.
    func land() {
        guard isSettling, let lifted else { return }
        if let card = cards[lifted.issue.id] { fly(to: card.frame) } else { fade() }
    }

    func place(_ id: String, under column: String, at frame: CGRect) { cards[id] = (column, frame) }

    /// Its card left: not when it already shows under another state, drawn before this one goes.
    func remove(_ id: String, from column: String) {
        if cards[id]?.column == column { cards[id] = nil }
    }

    /// Nothing moved: back to where it was.
    func giveUp() {
        guard lifted != nil else { return }
        target = nil
        push = 0
        isSettling = true
        fly(to: start)
    }

    private func fly(to frame: CGRect) {
        let id = liftedId
        withAnimation(.snappy(duration: 0.24)) {
            origin = frame.origin
        } completion: { [weak self] in
            self?.end(id)
        }
    }

    private func fade() {
        let id = liftedId
        withAnimation(.easeOut(duration: 0.18)) {
            isFading = true
        } completion: { [weak self] in
            self?.end(id)
        }
    }

    private func end(_ id: String?) {
        guard liftedId == id else { return }
        lifted = nil
        liftedId = nil
        isSettling = false
        isFading = false
    }

    /// How close to an edge the pointer makes it scroll.
    private static let edge: CGFloat = 56
}

/// The board or the list, as the surface issues are carried over.
struct LinearDragSurface<Card: View>: ViewModifier {
    let drag: LinearDragState
    let board: LinearBoardView
    /// What scrolls when the pointer nears an edge: the board sideways, the list down.
    let axis: Axis
    let onMove: (LinearIssueView, String) -> Void
    /// The issue as it is drawn in hand.
    @ViewBuilder let card: (LinearIssueView) -> Card

    @GestureState private var isDown = false

    func body(content: Content) -> some View {
        content
            .simultaneousGesture(
                DragGesture(minimumDistance: 5, coordinateSpace: .named(LinearDragState.space))
                    .updating($isDown) { _, isDown, _ in isDown = true }
                    .onChanged { value in
                        if drag.lifted == nil, !drag.begin(at: value.startLocation, on: board) { return }
                        drag.move(to: value.location, along: axis)
                    }
                    .onEnded { _ in end() }
            )
            // Taken away by the system (another app in front): the issue goes back.
            .onChange(of: isDown) {
                guard !isDown else { return }
                Task { if drag.lifted != nil, !drag.isSettling { drag.giveUp() } }
            }
            .overlay(alignment: .topLeading) { LinearLiftedCard(drag: drag, card: card) }
            .onGeometryChange(for: CGRect.self) { CGRect(origin: .zero, size: $0.size) } action: { drag.bounds = $0 }
            .coordinateSpace(.named(LinearDragState.space))
    }

    private func end() {
        guard let issue = drag.lifted?.issue, !drag.isSettling, let key = drag.drop() else { return }
        onMove(issue, key)
        Task {
            // The core moves it at once; its new place is known once drawn.
            for _ in 0..<20 {
                try? await Task.sleep(for: .milliseconds(40))
                if drag.shows(issue.id, under: key) { break }
            }
            drag.land()
        }
    }
}

/// The card in hand, over everything: raised, barely tilted.
private struct LinearLiftedCard<Card: View>: View {
    let drag: LinearDragState
    @ViewBuilder let card: (LinearIssueView) -> Card

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// A card tilts in hand; a row, as wide as the page, stays level.
    private func tilt(_ size: CGSize) -> Double {
        drag.isSettling || reduceMotion || size.width > 400 ? 0 : 1.2
    }

    var body: some View {
        if let lifted = drag.lifted {
            card(lifted.issue)
                .frame(width: lifted.size.width, height: lifted.size.height)
                .background(
                    RoundedRectangle(cornerRadius: Surfaces.panelRadius, style: .continuous).fill(Palette.overlay)
                )
                // One shadow for the card, not one per label showing through it.
                .compositingGroup()
                .shadow(color: .black.opacity(drag.isSettling ? 0.08 : 0.28), radius: drag.isSettling ? 4 : 18, y: drag.isSettling ? 1 : 10)
                .rotationEffect(.degrees(tilt(lifted.size)))
                .opacity(drag.isFading ? 0 : 1)
                .offset(x: drag.origin.x, y: drag.origin.y)
                .allowsHitTesting(false)
                .accessibilityHidden(true)
        }
    }
}

/// An issue's place: told to the drag, and left empty while the issue is in hand.
struct LinearIssuePlace: ViewModifier {
    let id: String
    /// The state it shows under.
    let column: String
    let drag: LinearDragState
    var radius: CGFloat = Surfaces.panelRadius

    func body(content: Content) -> some View {
        let isLifted = drag.liftedId == id
        content
            .opacity(isLifted ? 0 : 1)
            .background {
                if isLifted {
                    let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
                    shape.fill(Palette.controlFill)
                        .overlay(shape.strokeBorder(Palette.line, style: StrokeStyle(lineWidth: 1, dash: [4, 3])))
                }
            }
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .named(LinearDragState.space)) } action: {
                drag.place(id, under: column, at: $0)
            }
            .onDisappear { drag.remove(id, from: column) }
    }
}

/// A state's frame, told to the drag: where its cards can be dropped, and lit when one is over.
struct LinearDropZone: ViewModifier {
    let key: String
    let color: Color
    let drag: LinearDragState

    func body(content: Content) -> some View {
        content
            .overlay {
                if drag.target == key {
                    let shape = RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous)
                    if drag.accepts(key) {
                        shape.fill(color.opacity(0.1))
                            .overlay(shape.strokeBorder(color, lineWidth: 1.5))
                            .allowsHitTesting(false)
                    } else {
                        shape.strokeBorder(Palette.ink3, style: StrokeStyle(lineWidth: 1, dash: [4, 3]))
                            .overlay(alignment: .topTrailing) {
                                Text(tr("État absent de cette équipe"))
                                    .font(.system(size: 11, weight: .medium))
                                    .foregroundStyle(Palette.ink2)
                                    .padding(.horizontal, 8)
                                    .frame(height: 22)
                                    .background(Capsule().fill(Palette.overlay))
                                    .overlay(Capsule().strokeBorder(Palette.line, lineWidth: 1))
                                    .padding(8)
                            }
                            .allowsHitTesting(false)
                    }
                }
            }
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .named(LinearDragState.space)) } action: {
                drag.groups[key] = $0
                if drag.lifted != nil { drag.retarget() }
            }
            .onDisappear { drag.groups[key] = nil }
    }
}

/// What scrolls under an issue in hand: it moves on while the pointer stays near an edge. Its
/// position is its own state: scrolling draws none of what it holds again.
struct LinearDragScroll<Content: View>: View {
    let axis: Axis
    let drag: LinearDragState
    @ViewBuilder var content: Content

    @State private var position = ScrollPosition()
    @State private var metrics = Metrics()

    /// Where it stands and how far it can go; read while scrolling, never drawn.
    private final class Metrics {
        var offset: CGFloat = 0
        var limit: CGFloat = 0
    }

    var body: some View {
        ScrollView(axis == .horizontal ? .horizontal : .vertical) {
            content
        }
        .scrollContentBackground(.hidden)
        .scrollPosition($position)
        .onScrollGeometryChange(for: [CGFloat].self) { geometry in
            axis == .horizontal
                ? [geometry.contentOffset.x, geometry.contentSize.width - geometry.containerSize.width]
                : [geometry.contentOffset.y, geometry.contentSize.height - geometry.containerSize.height]
        } action: { _, next in
            metrics.offset = next[0]
            metrics.limit = max(0, next[1])
        }
        .task(id: drag.push) {
            let push = CGFloat(drag.push)
            guard push != 0 else { return }
            while !Task.isCancelled {
                let next = min(max(metrics.offset + push * 12, 0), metrics.limit)
                if next == metrics.offset { break }
                metrics.offset = next
                if axis == .horizontal { position.scrollTo(x: next) } else { position.scrollTo(y: next) }
                try? await Task.sleep(for: .milliseconds(16))
            }
        }
    }
}

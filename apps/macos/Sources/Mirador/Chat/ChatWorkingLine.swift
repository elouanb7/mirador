import AppKit
import MiradorCore
import SwiftUI

// MARK: - Previews' clock

private struct ChatFixedNowKey: EnvironmentKey {
    static let defaultValue: Int64? = nil
}

extension EnvironmentValues {
    /// Milliseconds since 1970 standing for now in the chat (the previews); nil: the clock.
    var chatFixedNow: Int64? {
        get { self[ChatFixedNowKey.self] }
        set { self[ChatFixedNowKey.self] = newValue }
    }
}

// MARK: - Line

/// « Claude travaille · 1 min 12 s », under the last message while the session runs: Mirador's
/// symbol in the accent (what turns is the system at work), its open ring and its glint going
/// round the lens, and a light passing over the words. Both move in the render server (Core
/// Animation, `WorkingLineView`), never in SwiftUI: a SwiftUI loop redraws the whole window at
/// every frame (charter, « Mouvement »). The time since the user's last message, when it is among
/// the messages read, changes once a second, and only on this line. With Reduce Motion, nothing
/// moves.
struct ChatWorkingLine: View {
    /// « Claude travaille… ».
    let text: String
    /// When the turn started: the user's last message, in ms since 1970.
    var since: Int64? = nil

    @Environment(\.chatStaticRendering) private var isStatic
    @Environment(\.chatFixedNow) private var fixedNow
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    static let markSize: CGFloat = 16
    static let spacing: CGFloat = 8

    var body: some View {
        if isStatic {
            still(time: since.map { Self.elapsed(since: $0, now: fixedNow ?? Self.milliseconds(Date())) })
        } else if let since {
            // A tick a second, counted from the turn's start: only this line is evaluated again.
            TimelineView(.periodic(from: Date(timeIntervalSince1970: Double(since) / 1000), by: 1)) { context in
                live(time: Self.elapsed(since: since, now: fixedNow ?? Self.milliseconds(context.date)))
            }
        } else {
            live(time: nil)
        }
    }

    /// « Claude travaille » when the time follows, « Claude travaille… » alone.
    private var words: String {
        guard since != nil, text.hasSuffix("…") else { return text }
        return String(text.dropLast())
    }

    private func live(time: String?) -> some View {
        WorkingLine(
            words: words,
            time: time.map { " · " + $0 },
            spoken: time.map { "\(words), \($0)" } ?? words,
            accent: Palette.run,
            ink: Palette.ink3,
            shine: Palette.ink,
            isAnimated: !reduceMotion
        )
    }

    /// For the previews, which draw no AppKit view: the symbol at rest, the light a third of the
    /// way over the words.
    private func still(time: String?) -> some View {
        HStack(spacing: 0) {
            WorkingMarkStill(size: Self.markSize, ink: Palette.run)
                .padding(.trailing, Self.spacing)
            Text(words)
                .foregroundStyle(Palette.ink3)
                .overlay {
                    Text(words)
                        .foregroundStyle(Palette.ink)
                        .mask {
                            LinearGradient(
                                stops: [.init(color: .clear, location: 0.05), .init(color: .black.opacity(0.8), location: 0.3), .init(color: .clear, location: 0.55)],
                                startPoint: .leading, endPoint: .trailing
                            )
                        }
                }
            if let time {
                Text(" · " + time)
                    .monospacedDigit()
                    .foregroundStyle(Palette.ink3)
            }
        }
        .font(.system(size: 12))
        .lineLimit(1)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(time.map { "\(words), \($0)" } ?? words)
    }

    /// « 12 s », « 4 min 05 s »; past an hour, the core's « 1 h 25 ».
    static func elapsed(since: Int64, now: Int64) -> String {
        let seconds = Int(max(0, now - since) / 1000)
        switch seconds {
        case ..<60: return "\(seconds) s"
        case ..<3600: return "\(seconds / 60) min " + String(format: "%02d", seconds % 60) + " s"
        default: return durationLabel(ms: now - since)
        }
    }

    private static func milliseconds(_ date: Date) -> Int64 {
        Int64(date.timeIntervalSince1970 * 1000)
    }
}

/// The working line's symbol at rest, in SwiftUI: the open ring towards the glint.
private struct WorkingMarkStill: View {
    let size: CGFloat
    let ink: Color

    @Environment(\.displayScale) private var displayScale

    var body: some View {
        ZStack {
            MarkGlyph.openRingPath(size: size)
                .stroke(ink, lineWidth: MarkGlyph.ringWidth(size: size))
            MarkGlyph.lensPath(size: size, glint: MarkGlyph.showsGlint(size: size, scale: displayScale))
                .fill(ink, style: FillStyle(eoFill: true))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

// MARK: - AppKit

private struct WorkingLine: NSViewRepresentable {
    let words: String
    /// « · 1 min 12 s », or nil.
    let time: String?
    /// For VoiceOver: « Claude travaille, 1 min 12 s ».
    let spoken: String
    let accent: Color
    let ink: Color
    let shine: Color
    let isAnimated: Bool

    func makeNSView(context: Context) -> WorkingLineView {
        WorkingLineView(markSize: ChatWorkingLine.markSize, spacing: ChatWorkingLine.spacing)
    }

    func updateNSView(_ view: WorkingLineView, context: Context) {
        view.update(
            words: words, time: time, spoken: spoken,
            accent: NSColor(accent), ink: NSColor(ink), shine: NSColor(shine),
            isAnimated: isAnimated
        )
    }

    func sizeThatFits(_ proposal: ProposedViewSize, nsView: WorkingLineView, context: Context) -> CGSize? {
        let size = nsView.lineSize
        return CGSize(width: min(size.width, proposal.width ?? size.width), height: size.height)
    }
}

/// The working line in AppKit: the symbol's layers, then one label for the words and the time,
/// and over the words a copy of them in `ink`, seen through a gradient that crosses them. The two
/// animations are Core Animation's, added once and played by the render server: the app draws
/// nothing at each frame, SwiftUI evaluates nothing. They stop when the view leaves its window,
/// and with Reduce Motion.
final class WorkingLineView: NSView {
    /// One turn of the symbol; one sweep of the light, within a cycle of the same length.
    static let period: CFTimeInterval = 2.0
    static let sweep: CFTimeInterval = 1.2
    /// A label's cell pads its text by 2 pt on each side.
    private static let cellPadding: CGFloat = 2

    private let markSize: CGFloat
    private let spacing: CGFloat
    private let mark: WorkingMarkView
    /// The words and the time, in `ink-3`.
    private let label = NSTextField(labelWithString: "")
    /// The words again, in `ink`, at the same place: only the light shows them.
    private let shineBox = NSView()
    private let shineLabel = NSTextField(labelWithString: "")
    /// The light: transparent, then nearly opaque, then transparent, as wide as the words; the
    /// mask of `shineBox`.
    private let band = CAGradientLayer()
    private var bandWidth: CGFloat = 0
    private var isAnimated = false
    private var content: (words: String, time: String?) = ("", nil)
    private var ink: NSColor = .secondaryLabelColor

    init(markSize: CGFloat, spacing: CGFloat) {
        self.markSize = markSize
        self.spacing = spacing
        mark = WorkingMarkView(size: markSize)
        super.init(frame: .zero)
        for field in [label, shineLabel] {
            field.font = .systemFont(ofSize: 12)
            field.lineBreakMode = .byTruncatingTail
            field.setAccessibilityElement(false)
        }
        addSubview(mark)
        addSubview(label)
        shineBox.wantsLayer = true
        shineBox.addSubview(shineLabel)
        addSubview(shineBox)
        // A light touch: at its brightest, four fifths of the way from `ink-3` to `ink`.
        band.colors = [NSColor.clear.cgColor, NSColor(white: 0, alpha: 0.8).cgColor, NSColor.clear.cgColor]
        band.locations = [0, 0.5, 1]
        band.startPoint = CGPoint(x: 0, y: 0.5)
        band.endPoint = CGPoint(x: 1, y: 0.5)
        setAccessibilityElement(true)
        setAccessibilityRole(.staticText)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    override var isFlipped: Bool { true }

    func update(
        words: String, time: String?, spoken: String,
        accent: NSColor, ink: NSColor, shine: NSColor, isAnimated: Bool
    ) {
        if content.words != words || content.time != time || self.ink != ink {
            content = (words, time)
            self.ink = ink
            let text = NSMutableAttributedString(
                string: words,
                attributes: [.font: NSFont.systemFont(ofSize: 12), .foregroundColor: ink]
            )
            if let time {
                // Figures of one width: the line does not shiver every second.
                text.append(NSAttributedString(
                    string: time,
                    attributes: [.font: NSFont.monospacedDigitSystemFont(ofSize: 12, weight: .regular), .foregroundColor: ink]
                ))
            }
            label.attributedStringValue = text
            shineLabel.stringValue = words
            needsLayout = true
        }
        shineLabel.textColor = shine
        mark.color = accent
        setAccessibilityLabel(spoken)
        if self.isAnimated != isAnimated {
            self.isAnimated = isAnimated
            updateAnimations()
        }
    }

    /// The symbol, the words and the time on one line.
    var lineSize: CGSize {
        let text = label.fittingSize
        return CGSize(
            width: ceil(markSize + spacing - Self.cellPadding + text.width),
            height: max(markSize, ceil(text.height))
        )
    }

    override func layout() {
        super.layout()
        let height = bounds.height
        mark.frame = CGRect(x: 0, y: ((height - markSize) / 2).rounded(), width: markSize, height: markSize)
        // The text itself starts `spacing` after the symbol.
        let x = markSize + spacing - Self.cellPadding
        let text = label.fittingSize
        let y = ((height - text.height) / 2).rounded()
        label.frame = CGRect(x: x, y: y, width: min(ceil(text.width), max(0, bounds.width - x)), height: text.height)
        let words = shineLabel.fittingSize
        shineBox.frame = CGRect(x: x, y: y, width: min(ceil(words.width), label.frame.width), height: text.height)
        shineLabel.frame = shineBox.bounds
        layoutBand()
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        updateAnimations()
    }

    /// The band rests left of the words; it crosses them only while animated.
    private func layoutBand() {
        guard let layer = shineBox.layer else { return }
        if layer.mask !== band { layer.mask = band }
        let size = shineBox.bounds.size
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        band.bounds = CGRect(origin: .zero, size: size)
        band.position = CGPoint(x: -size.width / 2, y: size.height / 2)
        CATransaction.commit()
        if bandWidth != size.width {
            bandWidth = size.width
            updateAnimations()
        }
    }

    private func updateAnimations() {
        let animates = isAnimated && window != nil
        mark.isTurning = animates
        shineBox.isHidden = !animates
        band.removeAnimation(forKey: "sweep")
        guard animates, bandWidth > 0 else { return }
        let move = CABasicAnimation(keyPath: "position.x")
        move.fromValue = -bandWidth / 2
        move.toValue = bandWidth * 1.5
        move.duration = Self.sweep
        move.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
        // The sweep, then a rest until the cycle ends.
        let cycle = CAAnimationGroup()
        cycle.animations = [move]
        cycle.duration = Self.period
        cycle.repeatCount = .infinity
        cycle.isRemovedOnCompletion = false
        cycle.preferredFrameRateRange = CAFrameRateRange(minimum: 15, maximum: 30, preferred: 30)
        band.add(cycle, forKey: "sweep")
    }
}

/// Mirador's symbol in layers: the open ring and the lens (its glint cut out) in one `spinner`
/// layer that turns round the lens's center, so that only the opening and the glint seem to
/// move. At rest the ring opens towards the glint, at the top left.
private final class WorkingMarkView: NSView {
    private let size: CGFloat
    private let spinner = CALayer()
    private let ring = CAShapeLayer()
    private let lens = CAShapeLayer()

    var color: NSColor = .controlAccentColor {
        didSet { if color != oldValue { applyColor() } }
    }

    var isTurning = false {
        didSet { if isTurning != oldValue { applyTurning() } }
    }

    init(size: CGFloat) {
        self.size = size
        super.init(frame: CGRect(x: 0, y: 0, width: size, height: size))
        // Layer-hosting: these layers are the view's, AppKit draws nothing in it.
        let host = CALayer()
        layer = host
        wantsLayer = true
        spinner.frame = CGRect(x: 0, y: 0, width: size, height: size)
        // The paths come from SwiftUI, y down: drawn this way, the glint and the opening face
        // the top left at rest (checked on the rendered layers, inside the flipped line view).
        spinner.isGeometryFlipped = true
        ring.fillColor = nil
        ring.lineCap = .butt
        ring.lineWidth = MarkGlyph.ringWidth(size: size)
        lens.fillRule = .evenOdd
        spinner.addSublayer(ring)
        spinner.addSublayer(lens)
        host.addSublayer(spinner)
        buildPaths()
        applyColor()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        buildPaths()
        applyColor()
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        buildPaths()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        applyColor()
    }

    /// The glint only where it covers two pixels (`MarkGlyph`).
    private func buildPaths() {
        let scale = window?.backingScaleFactor ?? 2
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        for layer in [spinner, ring, lens] {
            layer.contentsScale = scale
        }
        ring.path = MarkGlyph.openRingPath(size: size).cgPath
        lens.path = MarkGlyph.lensPath(size: size, glint: MarkGlyph.showsGlint(size: size, scale: scale)).cgPath
        CATransaction.commit()
    }

    /// The accent resolved in the view's appearance (layers take fixed colors).
    private func applyColor() {
        var resolved = color.cgColor
        effectiveAppearance.performAsCurrentDrawingAppearance {
            resolved = color.cgColor
        }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        ring.strokeColor = resolved
        lens.fillColor = resolved
        CATransaction.commit()
    }

    private func applyTurning() {
        spinner.removeAnimation(forKey: "turn")
        guard isTurning else { return }
        let turn = CABasicAnimation(keyPath: "transform.rotation.z")
        turn.fromValue = 0
        // Clockwise on screen: top left, then top (checked on the rendered layers).
        turn.toValue = -2 * Double.pi
        turn.duration = WorkingLineView.period
        turn.repeatCount = .infinity
        turn.isRemovedOnCompletion = false
        turn.preferredFrameRateRange = CAFrameRateRange(minimum: 15, maximum: 30, preferred: 30)
        spinner.add(turn, forKey: "turn")
    }
}

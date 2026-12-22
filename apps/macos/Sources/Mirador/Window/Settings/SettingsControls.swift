import AppKit
import MiradorCore
import SwiftUI

// MARK: - Navigation

/// The tabs of Réglages, as in the mockups: a column of entries at the left of the page (32 pt,
/// corners of 8, the chosen one on `sel` with a `line` ring). In a narrow window they wrap in
/// rows above the content instead. No entry is chosen while a search shows its results.
struct SettingsTabList: View {
    /// nil while searching.
    let selection: SettingsTab?
    var isCompact = false
    let onSelect: (SettingsTab) -> Void

    var body: some View {
        Group {
            if isCompact {
                FlowLayout(spacing: 2, lineSpacing: 2) { items }
            } else {
                VStack(alignment: .leading, spacing: 2) { items }
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Rubriques des réglages"))
    }

    private var items: some View {
        ForEach(SettingsTab.allCases) { tab in
            let isOn = tab == selection
            Button {
                onSelect(tab)
            } label: {
                HStack(spacing: Theme.Space.s2) {
                    Image(systemName: tab.symbol)
                        .font(.system(size: 13))
                        .foregroundStyle(isOn ? Palette.ink2 : Palette.ink3)
                        .frame(width: 18)
                        .accessibilityHidden(true)
                    Text(tab.title)
                        .font(.system(size: 13))
                        .lineLimit(1)
                    // A new version of Mirador, or of an AI tool, waits in this tab.
                    if tab == .general && AppUpdater.shared.incoming != nil
                        || tab == .aiTools && ToolVersionsState.shared.isWaiting {
                        if !isCompact { Spacer(minLength: 0) }
                        UpdateDot()
                    }
                }
                .frame(maxWidth: isCompact ? nil : .infinity, alignment: .leading)
            }
            .buttonStyle(SettingsTabStyle(isOn: isOn, isCompact: isCompact))
            .accessibilityAddTraits(isOn ? .isSelected : [])
        }
    }
}

private struct SettingsTabStyle: ButtonStyle {
    let isOn: Bool
    let isCompact: Bool

    func makeBody(configuration: Configuration) -> some View {
        Item(configuration: configuration, isOn: isOn, isCompact: isCompact)
    }

    private struct Item: View {
        let configuration: ButtonStyleConfiguration
        let isOn: Bool
        let isCompact: Bool
        @State private var isHovered = false

        var body: some View {
            let shape = RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
            configuration.label
                .foregroundStyle(isOn ? Palette.ink : Palette.ink2)
                .padding(.horizontal, 10)
                .frame(height: isCompact ? 28 : 32)
                .background {
                    if isOn {
                        shape.fill(SettingsColors.selection)
                            .overlay(shape.strokeBorder(Palette.line, lineWidth: 1))
                    } else if isHovered {
                        shape.fill(Palette.hover)
                    }
                }
                .contentShape(shape)
                .opacity(configuration.isPressed ? 0.7 : 1)
                .onHover { isHovered = $0 }
        }
    }
}

// MARK: - Search field

/// « Rechercher » (⌘F), at the top of the settings' navigation: `fill`, corners of 8; `card`
/// with the focus ring while typing.
struct SettingsSearchField: View {
    @Binding var text: String
    var isFocused: FocusState<Bool>.Binding
    /// ↩ : opens the chosen result.
    let onSubmit: () -> Void
    /// ↑ / ↓ : the previous or next result; false when there is none.
    let onMove: (Int) -> Bool

    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    private static var prompt: String { tr("Rechercher") }

    var body: some View {
        let focused = isFocused.wrappedValue
        HStack(spacing: Theme.Space.s2) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink3)
            if drawsFieldsAsText {
                Text(text.isEmpty ? Self.prompt : text)
                    .font(.system(size: 13))
                    .foregroundStyle(text.isEmpty ? Palette.ink3 : Palette.ink)
                    .lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                TextField(Self.prompt, text: $text, prompt: Text(Self.prompt).foregroundStyle(Palette.ink3))
                    .textFieldStyle(.plain)
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink)
                    .focused(isFocused)
                    .onSubmit(onSubmit)
                    .onExitCommand {
                        if text.isEmpty { isFocused.wrappedValue = false } else { text = "" }
                    }
                    .onKeyPress(.downArrow) { onMove(1) ? .handled : .ignored }
                    .onKeyPress(.upArrow) { onMove(-1) ? .handled : .ignored }
                    .accessibilityLabel(tr("Rechercher un réglage"))
            }
            if !text.isEmpty {
                Button {
                    text = ""
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                }
                .buttonStyle(.plain)
                .help(tr("Effacer"))
                .accessibilityLabel(tr("Effacer la recherche"))
            } else if !focused {
                KeyCaps(keys: ["⌘", "F"])
            }
        }
        .padding(.leading, 10)
        .padding(.trailing, 6)
        .frame(maxWidth: .infinity)
        .settlesSmallText()
        .frame(height: 30)
        .fieldChrome(isFocused: focused)
        .onTapGesture { isFocused.wrappedValue = true }
        .onOutsideClick { isFocused.wrappedValue = false }
    }
}

/// The look of the window's text fields (« Rechercher », a key to paste): `fill`, corners of 8,
/// no border; `card` with the focus ring while typing.
struct FieldChrome: ViewModifier {
    let isFocused: Bool

    @State private var isHovered = false
    @Environment(\.isEnabled) private var isEnabled

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
        content
            .background(shape.fill(isFocused ? Palette.card : (isHovered && isEnabled ? Palette.controlFillHover : Palette.controlFill)))
            .overlay {
                if isFocused {
                    // `0 0 0 1px focus-ring, 0 0 0 4px run-soft`.
                    shape.strokeBorder(Palette.focusRing, lineWidth: 1)
                    RoundedRectangle(cornerRadius: Theme.Radius.md + 2, style: .continuous)
                        .stroke(Palette.runSoft, lineWidth: 3)
                        .padding(-2)
                }
            }
            .contentShape(shape)
            .onHover { isHovered = $0 }
            .animation(.easeOut(duration: 0.12), value: isFocused)
    }
}

extension View {
    func fieldChrome(isFocused: Bool) -> some View {
        modifier(FieldChrome(isFocused: isFocused))
    }
}

// MARK: - Search results

/// The settings a search found, grouped by tab; a click opens the tab and lights the row up.
struct SettingsSearchResults: View {
    let results: [SettingsEntry]
    /// Chosen with ↑ / ↓ ; ↩ opens it (the first one when none is chosen).
    let selected: SettingsEntry.ID?
    let onOpen: (SettingsEntry) -> Void

    var body: some View {
        if results.isEmpty {
            SettingsPanel {
                SettingsPanelNote(text: tr("Aucun réglage ne correspond."))
            }
        } else {
            ForEach(SettingsIndex.grouped(results), id: \.tab) { group in
                ControlSection(title: group.tab.title, count: group.entries.count) {
                    SettingsPanel {
                        ForEach(group.entries) { entry in
                            resultRow(entry)
                        }
                    }
                }
            }
        }
    }

    private func resultRow(_ entry: SettingsEntry) -> some View {
        Button {
            onOpen(entry)
        } label: {
            SettingsRow {
                SettingsRowText(title: entry.title, subtitle: entry.subtitle ?? entry.hint, subtitleLines: 1)
                Image(systemName: "chevron.right")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(Palette.ink3)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(ResultRowStyle(isSelected: entry.id == selected))
        .accessibilityLabel("\(entry.title), \(entry.tab.title)")
        .accessibilityHint(tr("Ouvre la rubrique \(entry.tab.title)"))
    }

    private struct ResultRowStyle: ButtonStyle {
        let isSelected: Bool

        func makeBody(configuration: Configuration) -> some View {
            Row(configuration: configuration, isSelected: isSelected)
        }

        private struct Row: View {
            let configuration: ButtonStyleConfiguration
            let isSelected: Bool
            @State private var isHovered = false

            var body: some View {
                configuration.label
                    .background((isHovered || isSelected) ? Palette.hover : .clear)
                    .opacity(configuration.isPressed ? 0.7 : 1)
                    .onHover { isHovered = $0 }
            }
        }
    }
}

// MARK: - Rows

/// A title inside a section, above one of its lists: « Tous les projets ».
struct SubsectionTitle: View {
    let title: String

    init(_ title: String) {
        self.title = title
    }

    var body: some View {
        Text(title)
            .font(.system(size: 12, weight: .medium))
            .foregroundStyle(Palette.ink2)
            .padding(.leading, 4)
            .accessibilityAddTraits(.isHeader)
    }
}

/// Title and line below of a setting, then its error (triangle, `danger`) when there is one.
struct SettingText: View {
    let title: String
    var subtitle: String?
    var hint: String?
    var error: String?

    init(title: String, subtitle: String? = nil, hint: String? = nil, error: String? = nil) {
        self.title = title
        self.subtitle = subtitle
        self.hint = hint
        self.error = error
    }

    /// The words of the registry, so a search finds what the row shows.
    init(_ entry: SettingsEntry, subtitle: String? = nil, error: String? = nil) {
        self.init(title: entry.title, subtitle: subtitle ?? entry.subtitle, hint: entry.hint, error: error)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            SettingsRowText(title: title, subtitle: subtitle, hint: hint)
            if let error {
                InlineError(text: error)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// An error under a setting: triangle and sentence in `danger`.
struct InlineError: View {
    let text: String

    var body: some View {
        Label {
            Text(text)
                .fixedSize(horizontal: false, vertical: true)
        } icon: {
            Image(systemName: "exclamationmark.triangle")
                .symbolRenderingMode(.hierarchical)
        }
        .font(.calloutText)
        .foregroundStyle(Palette.danger)
        .labelStyle(InlineErrorLabelStyle())
    }
}

private struct InlineErrorLabelStyle: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 5) {
            configuration.icon
            configuration.title
        }
    }
}

/// A checkbox row (macOS checkbox: box first, then its words); the whole row toggles it.
struct CheckboxRow: View {
    let title: String
    var subtitle: String?
    /// Shown as they are, in `code`.
    var commands: [String] = []
    @Binding var isOn: Bool

    var body: some View {
        Button {
            isOn.toggle()
        } label: {
            SettingsRow(alignment: .top) {
                CheckboxMark(isOn: isOn)
                    .padding(.top, 1)
                VStack(alignment: .leading, spacing: 4) {
                    SettingsRowText(title: title, subtitle: subtitle)
                    ForEach(commands, id: \.self) { command in
                        Text(command)
                            .font(.code)
                            .foregroundStyle(Palette.ink2)
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(title)
        .accessibilityValue(isOn ? tr("Coché") : tr("Non coché"))
        .accessibilityAddTraits(.isToggle)
    }
}

/// A checkbox: 16 pt, corners of 4, the accent when ticked.
struct CheckboxMark: View {
    let isOn: Bool

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 4, style: .continuous)
        shape
            .fill(isOn ? Palette.run : Palette.card)
            .overlay {
                if isOn {
                    Image(systemName: "checkmark")
                        .font(.system(size: 9, weight: .bold))
                        .foregroundStyle(Palette.onRun)
                } else {
                    shape.strokeBorder(Palette.fieldBorder, lineWidth: 1)
                }
            }
            .frame(width: 16, height: 16)
            .accessibilityHidden(true)
    }
}

/// A missing permission, under the list: what to do (triangle, `danger`), then the button that
/// opens System Settings.
struct PermissionWarning: View {
    let text: String
    let action: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            // One Text, the symbol inline: a multi-line text next to a sibling in an HStack is
            // measured one line short.
            Text("\(Image(systemName: "exclamationmark.triangle")) \(text)")
                .font(.calloutText)
                .lineSpacing(Theme.LineSpacing.small)
                .foregroundStyle(Palette.danger)
                .fixedSize(horizontal: false, vertical: true)
            Button(tr("Ouvrir Réglages Système"), action: action)
                .buttonStyle(.window(.secondary, size: .sm))
                .fixedSize()
        }
        // Aligned with `HelpText`.
        .padding(.leading, 4)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

// MARK: - Controls

/// The segmented control of the mockups (`.mi-seg`): a `fill` track with corners of 8, the
/// chosen segment raised (`--seg-on`, white in light) in `ink`, the others in `ink-2`. Also the
/// tabs of a request's questions, in the window and in the notch: there, a check follows the
/// questions answered. The raised segment slides to the one chosen (not with Reduce Motion).
struct SegmentedControl<Value: Hashable>: View {
    let label: String
    let options: [(value: Value, title: String)]
    let selection: Value
    /// The options followed by a small check (the questions answered).
    var checked: Set<Value> = []
    /// The notch's colors, at its compact height; the titles shorten rather than overflow the card.
    var inNotch = false
    let onSelect: (Value) -> Void

    /// The raised segment, one shape that moves from a segment to the next.
    @Namespace private var raised
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        Group {
            if inNotch {
                // Its ideal width when the card has room, else the titles shorten (one track:
                // the raised segment must exist once).
                track
            } else {
                track.fixedSize()
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(label)
    }

    private var track: some View {
        HStack(spacing: 0) {
            ForEach(options.indices, id: \.self) { index in
                let option = options[index]
                let isOn = option.value == selection
                let isChecked = checked.contains(option.value)
                Button {
                    if !isOn { onSelect(option.value) }
                } label: {
                    HStack(spacing: 4) {
                        Text(option.title)
                            .truncationMode(.tail)
                        if isChecked {
                            Image(systemName: "checkmark")
                                .font(.system(size: 9, weight: .semibold))
                                .accessibilityHidden(true)
                        }
                    }
                }
                .buttonStyle(SegmentStyle(isOn: isOn, inNotch: inNotch, raised: raised))
                .accessibilityAddTraits(isOn ? .isSelected : [])
                .accessibilityValue(isChecked ? tr("répondue") : "")
            }
        }
        .padding(2)
        .background(
            RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
                .fill(inNotch ? Palette.notchHover : Palette.controlFill)
        )
        .animation(reduceMotion ? nil : Motion.segment, value: selection)
    }
}

/// How a raised segment slides to the one chosen: quick, without a bounce.
enum Motion {
    static let segment: Animation = .snappy(duration: 0.24)
}

private struct SegmentStyle: ButtonStyle {
    let isOn: Bool
    var inNotch = false
    let raised: Namespace.ID

    func makeBody(configuration: Configuration) -> some View {
        Segment(configuration: configuration, isOn: isOn, inNotch: inNotch, raised: raised)
    }

    private struct Segment: View {
        let configuration: ButtonStyleConfiguration
        let isOn: Bool
        let inNotch: Bool
        let raised: Namespace.ID
        @State private var isHovered = false
        @Environment(\.isEnabled) private var isEnabled

        var body: some View {
            let shape = RoundedRectangle(cornerRadius: 6, style: .continuous)
            configuration.label
                .font(.system(size: 12))
                .foregroundStyle(foreground)
                .lineLimit(1)
                .padding(.horizontal, inNotch ? 10 : 14)
                .frame(height: inNotch ? 22 : 26)
                .background {
                    if isOn {
                        // In the notch, one step up from the track, without a shadow.
                        Group {
                            if inNotch {
                                shape.fill(Palette.notchFillHover)
                            } else {
                                shape.fill(SettingsColors.segmentOn)
                                    .shadow(color: .black.opacity(0.12), radius: 1, y: 1)
                            }
                        }
                        .matchedGeometryEffect(id: "raised", in: raised)
                    } else if isHovered && isEnabled {
                        shape.fill(inNotch ? Palette.notchHover : Palette.hover)
                    }
                }
                .contentShape(shape)
                .opacity(isEnabled ? (configuration.isPressed ? 0.7 : 1) : 0.4)
                .onHover { isHovered = $0 }
        }

        private var foreground: Color {
            if inNotch { return isOn ? Palette.notchInk : Palette.notchInk2 }
            return isOn ? Palette.ink : Palette.ink2
        }
    }
}

/// The switch of the mockups: 34 × 20, accent when on, a white knob of 16.
struct SettingsSwitch: View {
    let label: String
    let isOn: Bool
    let onChange: (Bool) -> Void

    @Environment(\.isEnabled) private var isEnabled
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        Button {
            onChange(!isOn)
        } label: {
            Capsule()
                .fill(isOn ? Palette.run : Palette.controlFillHover)
                .frame(width: 34, height: 20)
                .overlay(alignment: isOn ? .trailing : .leading) {
                    Circle()
                        .fill(.white)
                        .frame(width: 16, height: 16)
                        .shadow(color: .black.opacity(0.3), radius: 1, x: 0, y: 1)
                        .padding(2)
                }
                .animation(reduceMotion ? nil : .timingCurve(0.3, 0.7, 0.4, 1, duration: 0.18), value: isOn)
                .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .opacity(isEnabled ? 1 : 0.4)
        .accessibilityLabel(label)
        .accessibilityValue(isOn ? tr("Activé") : tr("Désactivé"))
        .accessibilityAddTraits(.isToggle)
    }
}

/// − value +, on a `fill` block with corners of 8 (« Cartes affichées »).
struct ValueStepper: View {
    let label: String
    let value: Int
    let range: ClosedRange<Int>
    var step = 1
    var unit: String?
    let onChange: (Int) -> Void

    @Environment(\.isEnabled) private var isEnabled

    var body: some View {
        HStack(spacing: 0) {
            stepButton("−", to: value - step, label: tr("Moins"))
            Text(formatted)
                .font(.system(size: 13, design: .monospaced))
                .foregroundStyle(Palette.ink)
                .frame(minWidth: unit == nil ? 28 : 56)
                .opacity(isEnabled ? 1 : 0.4)
            stepButton("+", to: value + step, label: tr("Plus"))
        }
        .background(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous).fill(Palette.controlFill))
        .fixedSize()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityValue(formatted)
        .accessibilityAdjustableAction { direction in
            switch direction {
            case .increment: move(to: value + step)
            case .decrement: move(to: value - step)
            @unknown default: break
            }
        }
    }

    private var formatted: String {
        unit.map { "\(value) \($0)" } ?? "\(value)"
    }

    private func move(to target: Int) {
        if range.contains(target) { onChange(target) }
    }

    private func stepButton(_ symbol: String, to target: Int, label: String) -> some View {
        Button {
            move(to: target)
        } label: {
            Text(symbol)
                .font(.system(size: 15))
                .accessibilityLabel(label)
        }
        .buttonStyle(StepStyle())
        .disabled(!range.contains(target))
    }

    private struct StepStyle: ButtonStyle {
        func makeBody(configuration: Configuration) -> some View {
            StepButton(configuration: configuration)
        }
    }

    private struct StepButton: View {
        let configuration: ButtonStyleConfiguration
        @Environment(\.isEnabled) private var isEnabled
        @State private var isHovered = false

        var body: some View {
            let shape = RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
            configuration.label
                .foregroundStyle(Palette.ink)
                .frame(width: 30, height: 28)
                .background(shape.fill(isHovered && isEnabled ? Palette.controlFillHover : .clear))
                .contentShape(shape)
                .opacity(isEnabled ? (configuration.isPressed ? 0.6 : 1) : 0.35)
                .onHover { isHovered = $0 }
        }
    }
}

/// A slider of the mockups (« Délai avant ouverture »): a thin track filled in the accent up to
/// a white knob, in steps, its value in mono at the right.
struct SettingsSlider: View {
    let label: String
    let value: Int
    let range: ClosedRange<Int>
    let step: Int
    /// « 0,4 s ».
    let format: (Int) -> String
    let onChange: (Int) -> Void

    var width: CGFloat = 180

    @Environment(\.isEnabled) private var isEnabled
    /// The value under the finger while dragging; sent once, on release.
    @State private var dragged: Int?

    private static let knob: CGFloat = 16

    var body: some View {
        let shown = dragged ?? value
        HStack(spacing: Theme.Space.s3) {
            ZStack(alignment: .leading) {
                Capsule()
                    .fill(Palette.controlFillHover)
                    .frame(height: 4)
                Capsule()
                    .fill(Palette.run)
                    .frame(width: max(position(of: shown), 0) + Self.knob / 2, height: 4)
                Circle()
                    .fill(.white)
                    .frame(width: Self.knob, height: Self.knob)
                    .shadow(color: .black.opacity(0.3), radius: 1, y: 1)
                    .overlay(Circle().strokeBorder(.black.opacity(0.08), lineWidth: 0.5))
                    .offset(x: position(of: shown))
            }
            .frame(width: width, height: 20)
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 0)
                    .onChanged { gesture in dragged = snapped(at: gesture.location.x) }
                    .onEnded { gesture in
                        let next = snapped(at: gesture.location.x)
                        dragged = nil
                        if next != value { onChange(next) }
                    }
            )
            Text(format(shown))
                .font(.system(size: 13, design: .monospaced))
                .foregroundStyle(Palette.ink2)
                .frame(width: 48, alignment: .trailing)
        }
        .opacity(isEnabled ? 1 : 0.5)
        .fixedSize()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityValue(format(value))
        .accessibilityAdjustableAction { direction in
            switch direction {
            case .increment: move(to: value + step)
            case .decrement: move(to: value - step)
            @unknown default: break
            }
        }
    }

    private var travel: CGFloat { width - Self.knob }

    private func position(of value: Int) -> CGFloat {
        let span = CGFloat(range.upperBound - range.lowerBound)
        guard span > 0 else { return 0 }
        return travel * CGFloat(value.clamped(to: range) - range.lowerBound) / span
    }

    private func snapped(at x: CGFloat) -> Int {
        let fraction = min(max((x - Self.knob / 2) / travel, 0), 1)
        let raw = Double(range.lowerBound) + Double(range.upperBound - range.lowerBound) * Double(fraction)
        let steps = ((raw - Double(range.lowerBound)) / Double(step)).rounded()
        return (range.lowerBound + Int(steps) * step).clamped(to: range)
    }

    private func move(to target: Int) {
        if range.contains(target) { onChange(target) }
    }
}

/// The nine swatches of « Couleur » (`.mi-swatch`): 22 pt dots 10 apart, the chosen one ringed
/// in its own color, its name below. With `onSelectSystem`, « Couleur d’accent du Mac » comes
/// first: a multicolor disc, as « Multicolore » in Réglages Système.
struct SwatchPicker: View {
    let swatches: [Swatch]
    /// Lower case; nil with `onSelectSystem`: the Mac's accent is chosen.
    let selectedHex: String?
    /// A first dot, the Mac's own accent color.
    var onSelectSystem: (() -> Void)? = nil
    var label = tr("Couleur")
    let onSelect: (Swatch) -> Void

    /// The first dot's name, in its help and below the dots once chosen.
    static var systemName: String { tr("Couleur d’accent du Mac") }

    /// The disc of « Multicolore » in Réglages Système: the hues around, red at the top.
    static let multicolor = AngularGradient(
        colors: [.red, .orange, .yellow, .green, .mint, .blue, .purple, .pink, .red],
        center: .center,
        angle: .degrees(-90))

    var body: some View {
        VStack(alignment: .trailing, spacing: Theme.Space.s2) {
            HStack(spacing: 10) {
                if let onSelectSystem {
                    let isOn = selectedHex == nil
                    Button {
                        if !isOn { onSelectSystem() }
                    } label: {
                        SwatchDot(fill: Self.multicolor, isOn: isOn)
                    }
                    .buttonStyle(.plain)
                    .help(Self.systemName)
                    .accessibilityLabel(Self.systemName)
                    .accessibilityAddTraits(isOn ? .isSelected : [])
                }
                ForEach(swatches, id: \.hex) { swatch in
                    let isOn = swatch.hex.lowercased() == selectedHex
                    Button {
                        if !isOn { onSelect(swatch) }
                    } label: {
                        SwatchDot(fill: Color(nsColor: NSColor(hex: swatch.hex) ?? .gray), isOn: isOn)
                    }
                    .buttonStyle(.plain)
                    .help(swatch.name)
                    .accessibilityLabel(swatch.name)
                    .accessibilityAddTraits(isOn ? .isSelected : [])
                }
            }
            // Room for the ring of the chosen swatch.
            .padding(4)
            if let name = selectedName {
                Text(name)
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink2)
                    .padding(.trailing, 4)
            }
        }
        .fixedSize()
        .accessibilityElement(children: .contain)
        .accessibilityLabel(label)
    }

    private var selectedName: String? {
        if onSelectSystem != nil, selectedHex == nil { return Self.systemName }
        return swatches.first { $0.hex.lowercased() == selectedHex }?.name
    }
}

private struct SwatchDot<Fill: ShapeStyle>: View {
    let fill: Fill
    let isOn: Bool

    @State private var isHovered = false

    var body: some View {
        Circle()
            .fill(fill)
            .overlay(Circle().strokeBorder(.black.opacity(0.15), lineWidth: 1))
            .frame(width: 22, height: 22)
            // `box-shadow: 0 0 0 2px window, 0 0 0 4px <color>`: a ring of its own color.
            .overlay {
                if isOn {
                    Circle().strokeBorder(fill, lineWidth: 2).padding(-4)
                }
            }
            .scaleEffect(isHovered && !isOn ? 1.08 : 1)
            .animation(.easeOut(duration: 0.12), value: isHovered)
            .contentShape(Circle())
            .onHover { isHovered = $0 }
    }
}

/// A shortcut as one keycap: « ⌃⌥Space » as « ⌃⌥ Espace ».
struct ShortcutKeyCaps: View {
    let shortcut: String

    var body: some View {
        KeyCaps(keys: Self.keys(of: shortcut))
            .accessibilityHidden(false)
            .accessibilityLabel(shortcut.isEmpty ? tr("Aucun") : shortcut)
    }

    /// The modifiers, then the key; « Space » in the interface's language.
    static func keys(of shortcut: String) -> [String] {
        guard !shortcut.isEmpty else { return [tr("Aucun")] }
        let modifiers = shortcut.prefix { "⌃⌥⇧⌘".contains($0) }.map(String.init)
        let key = shortcut.dropFirst(modifiers.count).trimmingCharacters(in: .whitespaces)
        let shown = key.lowercased() == "space" ? tr("Espace") : key.uppercased()
        return modifiers + (shown.isEmpty ? [] : [shown])
    }
}

extension Int {
    func clamped(to range: ClosedRange<Int>) -> Int {
        Swift.min(Swift.max(self, range.lowerBound), range.upperBound)
    }
}

import AppKit
import MiradorCore
import SwiftUI

/// What the form of Règles asks the core; the previews hand it samples.
struct AddRulesActions {
    var targets: () async throws -> [RuleTargetView]
    /// What the text would add to the file: nothing is written.
    var draft: (_ file: String, _ text: String) async throws -> RuleDraftView
    /// « Ajouter … règles » : written, after a copy of the file. Only on a click.
    var add: (_ file: String, _ text: String) async throws -> AddedRulesView
}

/// The form as a preview shows it.
struct AddRulesPreview {
    var text: String
    var targets: [RuleTargetView]
    var draft: RuleDraftView?
    var error: String?
}

/// « Ajouter des règles » : for which projects, then one rule per line (or a list pasted from a
/// `settings.json`). Under the field, each rule as it will be written, the ones already there and
/// the ones Claude Code would ignore, read by the core as the user types; « Ajouter 3 règles »
/// writes the new ones at once. The lines to correct stay in the field.
struct AddRulesForm: View {
    let actions: AddRulesActions
    /// Something was written: « 3 règles ajoutées · Portail client », and whether the form is done.
    let onAdded: (_ message: String, _ isDone: Bool) -> Void
    let onCancel: () -> Void

    @State private var text: String
    @State private var targets: [RuleTargetView]
    @State private var file: String?
    @State private var draft: RuleDraftView?
    /// What `draft` was read from: « Ajouter » only writes what is shown.
    @State private var draftKey: DraftKey?
    @State private var error: String?
    @State private var isAdding = false
    @State private var showsAll = false
    @State private var isFocused: Bool
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    init(
        actions: AddRulesActions,
        preview: AddRulesPreview? = nil,
        onAdded: @escaping (_ message: String, _ isDone: Bool) -> Void,
        onCancel: @escaping () -> Void
    ) {
        self.actions = actions
        self.onAdded = onAdded
        self.onCancel = onCancel
        _text = State(initialValue: preview?.text ?? "")
        _targets = State(initialValue: preview?.targets ?? [])
        _file = State(initialValue: preview?.targets.first?.file)
        _draft = State(initialValue: preview?.draft)
        _error = State(initialValue: preview?.error)
        _isFocused = State(initialValue: preview != nil)
    }

    /// What the preview under the field depends on.
    private struct DraftKey: Equatable {
        var file: String?
        var text: String
    }

    private var target: RuleTargetView? { targets.first { $0.file == file } }
    private var newCount: Int { Int(draft?.newCount ?? 0) }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            HStack(alignment: .top, spacing: Theme.Space.s4) {
                SettingsRowText(
                    title: tr("Ajouter des règles"),
                    subtitle: tr("Une par ligne : une commande, ou une règle de Claude Code. Une liste copiée d’un settings.json marche aussi.")
                )
                targetPicker
            }
            field
            if let draft, !draft.rules.isEmpty {
                rows(draft)
            }
            if let note = draft?.note {
                Text(note)
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink2)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if let error {
                InlineError(text: error)
            }
            footer
        }
        .padding(Theme.Space.s4)
        .frame(maxWidth: .infinity, alignment: .leading)
        .controlPanel()
        .task {
            guard !drawsFieldsAsText else { return }
            do {
                targets = try await actions.targets()
                file = file ?? targets.first?.file
            } catch {
                self.error = coreErrorMessage(error)
            }
        }
        // Read again a moment after the last key; a newer text cancels the older reading.
        .task(id: DraftKey(file: file, text: text)) { await read() }
    }

    // MARK: Destination

    @ViewBuilder
    private var targetPicker: some View {
        if drawsFieldsAsText {
            // Previews: the menu control cannot be drawn there.
            Text(target?.title ?? "")
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink)
                .padding(.horizontal, 10)
                .frame(height: 26)
                .background(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous).fill(Palette.controlFill))
                .fixedSize()
        } else if !targets.isEmpty {
            Picker(tr("Pour quels projets"), selection: $file) {
                ForEach(targets, id: \.file) { target in
                    Text(target.title).tag(Optional(target.file))
                    if target.file == targets.first?.file, targets.count > 1 { Divider() }
                }
            }
            .labelsHidden()
            .pickerStyle(.menu)
            .fixedSize()
            .disabled(isAdding)
        }
    }

    // MARK: Field

    /// Not translated: what is typed as is.
    private static let example = "pnpm *\nBash(git commit *)\nWebFetch(domain:docs.rs)"

    private var field: some View {
        ZStack(alignment: .topLeading) {
            if text.isEmpty {
                Text(verbatim: Self.example)
                    .foregroundStyle(Palette.ink3)
                    .accessibilityHidden(true)
                    .allowsHitTesting(false)
            }
            if drawsFieldsAsText {
                Text(verbatim: text)
                    .foregroundStyle(Palette.ink)
            } else {
                RulesTextView(
                    text: $text, isFocused: $isFocused, isEditable: !isAdding, onEscape: onCancel)
            }
        }
        .font(.system(size: 12, design: .monospaced))
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .frame(height: RulesTextView.lineHeight * 6, alignment: .topLeading)
        .clipped()
        .padding(.vertical, 8)
        .padding(.horizontal, 10)
        .fieldChrome(isFocused: isFocused && !isAdding)
    }

    // MARK: What will be written

    private func rows(_ draft: RuleDraftView) -> some View {
        let visible = showsAll ? draft.rules : Array(draft.rules.prefix(Int(draft.shown)))
        let rest = draft.rules.count - visible.count
        return VStack(alignment: .leading, spacing: 6) {
            ForEach(Array(visible.enumerated()), id: \.offset) { _, line in
                row(line)
            }
            if rest > 0 {
                Button(tr(rest, one: "Afficher la dernière règle", other: "Afficher les \(rest) autres règles")) { showsAll = true }
                    .buttonStyle(.window(.quiet, size: .sm))
            }
        }
    }

    private func row(_ line: RuleDraftLine) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
            Image(systemName: Self.symbol(line.state))
                .font(.system(size: 10, weight: .semibold))
                .foregroundStyle(line.state == .invalid ? Palette.danger : Palette.ink3)
                .frame(width: 14)
                .accessibilityLabel(Self.label(line.state))
            Text(verbatim: line.rule)
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(line.state == .new ? Palette.ink : Palette.ink3)
                .lineLimit(1)
                .truncationMode(.middle)
                .help(line.rule)
                .layoutPriority(1)
            if let note = line.note {
                Text(note)
                    .font(.system(size: 12))
                    .foregroundStyle(line.state == .invalid ? Palette.danger : Palette.ink3)
                    .lineLimit(2)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
        }
        .accessibilityElement(children: .combine)
    }

    private static func symbol(_ state: RuleDraftState) -> String {
        switch state {
        case .new: "plus"
        case .present: "checkmark"
        case .invalid: "exclamationmark.triangle"
        }
    }

    private static func label(_ state: RuleDraftState) -> String {
        switch state {
        case .new: tr("Nouvelle")
        case .present: tr("Déjà autorisée")
        case .invalid: tr("À corriger")
        }
    }

    // MARK: Buttons

    private var footer: some View {
        HStack(spacing: Theme.Space.s2) {
            if let target {
                Text(tr("Dans \(target.fileLabel), copié d’abord en .bak."))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(2)
                    .truncationMode(.middle)
                    .fixedSize(horizontal: false, vertical: true)
                    .help(target.fileLabel)
            }
            Spacer(minLength: Theme.Space.s2)
            Button(tr("Annuler"), action: onCancel)
                .buttonStyle(.window(.quiet, size: .sm))
                .disabled(isAdding)
                .fixedSize()
            Button(draft?.addLabel ?? tr("Ajouter"), action: add)
                .buttonStyle(.window(.accent, size: .sm))
                .disabled(newCount == 0 || isAdding)
                .fixedSize()
        }
    }

    // MARK: Core

    private func read() async {
        guard !drawsFieldsAsText, let file else { return }
        if text.isEmpty {
            draft = nil
            return
        }
        try? await Task.sleep(for: .milliseconds(150))
        guard !Task.isCancelled else { return }
        do {
            let read = try await actions.draft(file, text)
            guard !Task.isCancelled else { return }
            draft = read
            draftKey = DraftKey(file: file, text: text)
            error = nil
        } catch {
            guard !Task.isCancelled else { return }
            draft = nil
            self.error = coreErrorMessage(error)
        }
    }

    private func add() {
        guard let file, newCount > 0, !isAdding, draftKey == DraftKey(file: file, text: text) else { return }
        isAdding = true
        let sent = text
        Task {
            defer { isAdding = false }
            do {
                let added = try await actions.add(file, sent)
                error = nil
                showsAll = false
                text = added.left
                if added.left.isEmpty { draft = nil }
                if let message = added.message { onAdded(message, added.left.isEmpty) }
            } catch {
                self.error = coreErrorMessage(error)
            }
        }
    }
}

// MARK: - Field

/// A plain-text field for code: several lines (↩ starts a new one), no smart quotes nor dashes,
/// which would change a rule. Échap cancels, Tab goes to the buttons.
private struct RulesTextView: NSViewRepresentable {
    @Binding var text: String
    @Binding var isFocused: Bool
    let isEditable: Bool
    let onEscape: () -> Void

    static let font = NSFont.monospacedSystemFont(ofSize: 12, weight: .regular)
    static let lineHeight: CGFloat = ceil(NSLayoutManager().defaultLineHeight(for: font))

    func makeCoordinator() -> Coordinator { Coordinator(parent: self) }

    func makeNSView(context: Context) -> NSScrollView {
        let scroll = NSScrollView()
        scroll.drawsBackground = false
        scroll.borderType = .noBorder
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay

        let textView = ComposerNSTextView(usingTextLayoutManager: false)
        textView.delegate = context.coordinator
        textView.onFocusChange = { [weak coordinator = context.coordinator] focused in
            DispatchQueue.main.async { coordinator?.parent.isFocused = focused }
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
        textView.isAutomaticQuoteSubstitutionEnabled = false
        textView.isAutomaticDashSubstitutionEnabled = false
        textView.isAutomaticTextReplacementEnabled = false
        textView.isAutomaticSpellingCorrectionEnabled = false
        textView.isContinuousSpellCheckingEnabled = false
        textView.string = text
        textView.setAccessibilityLabel(tr("Règles à ajouter, une par ligne"))
        // Opened on a click on « Ajouter »: ready to type.
        textView.focusesOnAppear = true
        scroll.documentView = textView
        return scroll
    }

    func updateNSView(_ scroll: NSScrollView, context: Context) {
        context.coordinator.parent = self
        guard let textView = scroll.documentView as? ComposerNSTextView else { return }
        if textView.string != text, !textView.hasMarkedText() { textView.replaceText(text) }
        textView.isEditable = isEditable
    }

    @MainActor
    final class Coordinator: NSObject, NSTextViewDelegate {
        var parent: RulesTextView

        init(parent: RulesTextView) { self.parent = parent }

        func textDidChange(_ notification: Notification) {
            guard let textView = notification.object as? NSTextView, !textView.hasMarkedText() else { return }
            parent.text = textView.string
        }

        func textView(_ textView: NSTextView, doCommandBy selector: Selector) -> Bool {
            switch selector {
            case #selector(NSResponder.cancelOperation(_:)):
                parent.onEscape()
            case #selector(NSResponder.insertTab(_:)):
                textView.window?.selectNextKeyView(nil)
            case #selector(NSResponder.insertBacktab(_:)):
                textView.window?.selectPreviousKeyView(nil)
            default:
                return false
            }
            return true
        }
    }
}

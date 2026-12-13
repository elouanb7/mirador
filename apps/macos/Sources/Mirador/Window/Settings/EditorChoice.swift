import MiradorCore
import SwiftUI

/// The editors of the VS Code family Mirador knows (Cursor, VS Code, Windsurf, Kiro…), each with
/// a checkbox: Mirador watches the windows of the ticked ones (thumbnails, putting a window in
/// front). Then the editor new sessions start in. Réglages › Éditeurs; the first setup lays the
/// same two pieces out its own way (`EditorChecklist`, `DefaultEditorControl`).
struct EditorChoice: View {
    /// nil while the core reads the apps folders.
    let editors: [EditorView]?
    /// The ticked editors.
    let chosen: [String]
    /// The editor new sessions start in.
    let defaultEditor: String
    /// Both at once: ticking an editor may also make it the default.
    let onChange: (_ chosen: [String], _ defaultEditor: String) -> Void

    var body: some View {
        SettingsPanel {
            EditorChecklistRows(editors: editors, chosen: chosen, defaultEditor: defaultEditor, onChange: onChange)
            if let editors, !DefaultEditorControl.launchable(editors, chosen: chosen, defaultEditor: defaultEditor).isEmpty {
                SettingsRow {
                    SettingText(SettingsIndex.defaultEditor)
                    DefaultEditorControl(editors: editors, chosen: chosen, defaultEditor: defaultEditor, onChange: onChange)
                }
                .settingsAnchor(.defaultEditor)
            }
        }
        .settingsAnchor(.editorList, isList: true)
    }

    /// « Installé · extension Claude Code », « Installé, sans l’extension Claude Code »,
    /// « Non installé ».
    static func state(of editor: EditorView) -> String {
        switch (editor.installed, editor.claudeExtension) {
        case (true, true): tr("Installé · extension Claude Code")
        case (true, false): tr("Installé, sans l’extension Claude Code")
        case (false, _): tr("Non installé")
        }
    }

    /// Ticks or unticks an editor; the default moves to a ticked one when its own goes.
    static func toggle(
        _ id: String, _ isOn: Bool, chosen: [String], defaultEditor: String,
        onChange: (_ chosen: [String], _ defaultEditor: String) -> Void
    ) {
        var ids = chosen
        var main = defaultEditor
        if isOn {
            if !ids.contains(id) { ids.append(id) }
            if !ids.contains(main) { main = id }
        } else {
            ids.removeAll { $0 == id }
            if main == id, let next = ids.first { main = next }
        }
        onChange(ids, main)
    }

    /// What to tick first: the editors found with the Claude Code extension, else the installed
    /// ones, else the current default.
    static func preselection(_ editors: [EditorView], settings: SettingsView) -> [String] {
        if !settings.editors.isEmpty { return settings.editors }
        let withExtension = editors.filter { $0.installed && $0.claudeExtension }.map(\.id)
        if !withExtension.isEmpty { return withExtension }
        let installed = editors.filter(\.installed).map(\.id)
        return installed.isEmpty ? [settings.editor] : installed
    }
}

/// The editors on a panel, one checkbox row each (mockup « Bienvenue »).
struct EditorChecklist: View {
    let editors: [EditorView]?
    let chosen: [String]
    let defaultEditor: String
    let onChange: (_ chosen: [String], _ defaultEditor: String) -> Void

    var body: some View {
        SettingsPanel {
            EditorChecklistRows(editors: editors, chosen: chosen, defaultEditor: defaultEditor, onChange: onChange)
        }
    }
}

/// The rows themselves: box, initials in a sunken tile, name, and whether the Claude Code
/// extension is there (in `signal-text` when it is missing: Mirador will not see its sessions).
private struct EditorChecklistRows: View {
    let editors: [EditorView]?
    let chosen: [String]
    let defaultEditor: String
    let onChange: (_ chosen: [String], _ defaultEditor: String) -> Void

    var body: some View {
        if let editors {
            ForEach(editors, id: \.id) { editor in
                row(editor)
            }
        } else {
            SettingsPanelNote(text: tr("Recherche des éditeurs…"), isBusy: true)
        }
    }

    private func row(_ editor: EditorView) -> some View {
        let isOn = chosen.contains(editor.id)
        return Button {
            EditorChoice.toggle(editor.id, !isOn, chosen: chosen, defaultEditor: defaultEditor, onChange: onChange)
        } label: {
            HStack(spacing: Theme.Space.s3) {
                CheckboxMark(isOn: isOn)
                Text(Self.initials(of: editor.name))
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(Palette.ink2)
                    .frame(width: 28, height: 28)
                    .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: 7, style: .continuous)))
                    .overlay(RoundedRectangle(cornerRadius: 7, style: .continuous).strokeBorder(Palette.line, lineWidth: 1))
                VStack(alignment: .leading, spacing: 1) {
                    Text(editor.name)
                        .font(.system(size: 13))
                        .foregroundStyle(Palette.ink)
                    Text(EditorChoice.state(of: editor))
                        .font(.system(size: 12))
                        .foregroundStyle(editor.installed && !editor.claudeExtension ? Palette.signalText : Palette.ink3)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .padding(.vertical, Theme.Space.s2)
            .padding(.horizontal, 14)
            .frame(maxWidth: .infinity, minHeight: 52, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .opacity(editor.installed ? 1 : 0.6)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(editor.name), \(EditorChoice.state(of: editor))")
        .accessibilityValue(isOn ? tr("Coché") : tr("Non coché"))
        .accessibilityAddTraits(.isToggle)
    }

    /// « Cursor » → « C », « VS Code » and « Visual Studio Code » → « VS ».
    static func initials(of name: String) -> String {
        let words = name.split(separator: " ").map(String.init)
        guard let first = words.first else { return "" }
        if first.count <= 3, first == first.uppercased() { return first }
        if words.count >= 3, let second = words.dropFirst().first, second.first?.isUppercase == true {
            return String(first.prefix(1) + second.prefix(1)).uppercased()
        }
        return String(first.prefix(1)).uppercased()
    }
}

/// « Éditeur des nouvelles sessions »: a segmented control over the ticked editors that can
/// start a session, a menu past four.
struct DefaultEditorControl: View {
    let editors: [EditorView]
    let chosen: [String]
    let defaultEditor: String
    let onChange: (_ chosen: [String], _ defaultEditor: String) -> Void

    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    var body: some View {
        let options = Self.launchable(editors, chosen: chosen, defaultEditor: defaultEditor)
        if options.count <= 4 {
            SegmentedControl(
                label: SettingsIndex.defaultEditor.title,
                options: options.map { ($0.id, $0.name) },
                selection: defaultEditor
            ) { onChange(chosen, $0) }
        } else if drawsFieldsAsText {
            // Previews: the menu control cannot be drawn there.
            Text(editors.first { $0.id == defaultEditor }?.name ?? defaultEditor)
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink)
                .padding(.horizontal, 10)
                .frame(height: 26)
                .background(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous).fill(Palette.controlFill))
        } else {
            Picker(SettingsIndex.defaultEditor.title, selection: Binding(
                get: { defaultEditor },
                set: { onChange(chosen, $0) }
            )) {
                ForEach(options, id: \.id) { editor in
                    Text(editor.name).tag(editor.id)
                }
            }
            .labelsHidden()
            .pickerStyle(.menu)
            .fixedSize()
        }
    }

    /// The editors a session can start in: ticked or the current default, with the extension's
    /// link.
    static func launchable(_ editors: [EditorView], chosen: [String], defaultEditor: String) -> [EditorView] {
        editors.filter { $0.canLaunch && (chosen.contains($0.id) || $0.id == defaultEditor) }
    }
}

/// The first launch (`SettingsView.setupDone` false), as in the mockup « Bienvenue »: which
/// editors Mirador follows, where new sessions start, and what « Connecter Claude Code » will
/// change. « Passer » keeps the defaults; both close it for good (Réglages › Éditeurs ›
/// « Relancer la configuration » shows it again). « Terminer et connecter Claude Code » opens
/// Réglages › Intégrations, where the connection is confirmed with its options.
struct SetupSheet: View {
    let settings: SettingsView
    let loadEditors: () async -> [EditorView]
    let onDone: (SettingsView) -> Void
    /// « Terminer, puis connecter Claude Code »: Réglages › Intégrations.
    let onConnect: (SettingsView) -> Void
    /// « Suivi des tâches dans STATUS.md » : the rule's state, read from `~/.claude/CLAUDE.md`.
    var loadStatusRule: () -> StatusRuleView? = { nil }
    /// « Ajouter à CLAUDE.md », on its click, with the rules to write: the error to show, nil
    /// when written.
    var installClaudeRules: ([ClaudeRule]) -> String? = { _ in nil }

    @State private var editors: [EditorView]?
    @State private var statusRule: StatusRuleView?
    @State private var statusRuleError: String?
    /// Previews: the rule's text unfolded.
    private var showsRuleText = false
    @State private var chosen: [String] = []
    @State private var defaultEditor = "cursor"
    @Environment(\.colorScheme) private var colorScheme

    init(
        settings: SettingsView,
        loadEditors: @escaping () async -> [EditorView],
        onDone: @escaping (SettingsView) -> Void,
        onConnect: @escaping (SettingsView) -> Void,
        loadStatusRule: @escaping () -> StatusRuleView? = { nil },
        installClaudeRules: @escaping ([ClaudeRule]) -> String? = { _ in nil },
        previewEditors: [EditorView]? = nil,
        previewStatusRule: StatusRuleView? = nil,
        previewShowsRuleText: Bool = false
    ) {
        self.settings = settings
        self.loadEditors = loadEditors
        self.onDone = onDone
        self.onConnect = onConnect
        self.loadStatusRule = loadStatusRule
        self.installClaudeRules = installClaudeRules
        _statusRule = State(initialValue: previewStatusRule)
        showsRuleText = previewShowsRuleText
        // Previews: drawn without running the task.
        if let previewEditors {
            _editors = State(initialValue: previewEditors)
            _chosen = State(initialValue: EditorChoice.preselection(previewEditors, settings: settings))
            _defaultEditor = State(initialValue: settings.editor)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: Theme.Space.s2) {
                Mark(size: 32, tone: colorScheme == .dark ? .brandReverse : .brand)
                    .padding(.bottom, Theme.Space.s2)
                Text(tr("Bienvenue dans Mirador"))
                    .font(.system(size: 22, weight: .medium))
                    .foregroundStyle(Palette.ink)
                Text(tr("Mirador suit les sessions Claude Code et ouvre chaque projet dans son éditeur. Éditeurs trouvés sur ce Mac :"))
                    .font(.system(size: 13))
                    .lineSpacing(Theme.LineSpacing.body)
                    .foregroundStyle(Palette.ink2)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.top, 28)
            .padding(.horizontal, 28)
            .padding(.bottom, 20)

            // The installed ones only (all of them when none is): the others wait in Réglages.
            EditorChecklist(editors: shown, chosen: chosen, defaultEditor: defaultEditor, onChange: choose)
                .padding(.horizontal, 28)

            if let shown, !DefaultEditorControl.launchable(shown, chosen: chosen, defaultEditor: defaultEditor).isEmpty {
                HStack(spacing: Theme.Space.s4) {
                    SettingsRowText(title: SettingsIndex.defaultEditor.title, subtitle: SettingsIndex.defaultEditor.subtitle)
                    DefaultEditorControl(editors: shown, chosen: chosen, defaultEditor: defaultEditor, onChange: choose)
                }
                .padding(.top, Theme.Space.s4)
                .padding(.horizontal, 28)
            }

            connectionNote
                .padding(.top, 20)
                .padding(.horizontal, 28)

            // The rule in CLAUDE.md, written only on its own button (StatusRuleViews.swift).
            if let statusRule {
                StatusRuleSetupStep(
                    rule: statusRule,
                    error: statusRuleError,
                    onInstall: { rules in
                        statusRuleError = installClaudeRules(rules)
                        self.statusRule = loadStatusRule() ?? self.statusRule
                    },
                    showsText: showsRuleText
                )
                .padding(.top, Theme.Space.s3)
                .padding(.horizontal, 28)
            }

            Text(tr("Les sessions lancées dans un terminal ou un IDE JetBrains sont reconnues aussi."))
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, Theme.Space.s4)
                .padding(.horizontal, 28)

            Rectangle()
                .fill(Palette.line)
                .frame(height: 1)
                .padding(.top, Theme.Space.s6)
            HStack(spacing: Theme.Space.s2) {
                Button(tr("Passer")) { onDone(skipped) }
                    .buttonStyle(.window(.quiet))
                Spacer()
                Button(tr("Terminer")) { onDone(chosenSettings) }
                    .buttonStyle(.window(.secondary))
                Button(tr("Terminer et connecter Claude Code")) { onConnect(chosenSettings) }
                    .buttonStyle(.window(.ink))
                    .keyboardShortcut(.defaultAction)
            }
            .padding(.top, Theme.Space.s4)
            .padding(.horizontal, 28)
            .padding(.bottom, 20)
        }
        .frame(width: 560)
        .background(Palette.paper)
        .task {
            if statusRule == nil { statusRule = loadStatusRule() }
            guard editors == nil else { return }
            defaultEditor = settings.editor
            let found = await loadEditors()
            chosen = EditorChoice.preselection(found, settings: settings)
            if !found.contains(where: { $0.id == defaultEditor && $0.installed }),
               let first = found.first(where: { chosen.contains($0.id) && $0.canLaunch }) {
                defaultEditor = first.id
            }
            editors = found
        }
    }

    /// What « Connecter Claude Code » changes, before it is asked (a sunken note).
    private var connectionNote: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(tr("Connecter Claude Code"))
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(Palette.ink)
            VStack(alignment: .leading, spacing: 3) {
                // The paths in `code`: Markdown keeps the sentence whole for its translation.
                bullet(Text(LocalizedStringKey(tr("Copie de `~/.claude/settings.json` en `settings.json.bak`"))))
                bullet(Text(tr("Ajout des hooks qui envoient à Mirador les autorisations et les questions, et de la ligne d’état qui relève l’usage du forfait")))
                bullet(Text(tr("Rien d’autre ne change ; Réglages › Intégrations les retire")))
            }
        }
        .font(.system(size: 12))
        .foregroundStyle(Palette.ink2)
        .padding(.vertical, Theme.Space.s3)
        .padding(.horizontal, 14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous)))
        .accessibilityElement(children: .combine)
    }

    private func bullet(_ text: Text) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Text("•")
            text.fixedSize(horizontal: false, vertical: true)
        }
    }

    private func choose(_ ids: [String], _ main: String) {
        chosen = ids
        defaultEditor = main
    }

    private var shown: [EditorView]? {
        editors.map { list in list.contains(where: \.installed) ? list.filter(\.installed) : list }
    }

    private var skipped: SettingsView {
        var next = settings
        next.setupDone = true
        return next
    }

    private var chosenSettings: SettingsView {
        var next = settings
        next.editors = chosen
        next.editor = defaultEditor
        next.setupDone = true
        return next
    }
}

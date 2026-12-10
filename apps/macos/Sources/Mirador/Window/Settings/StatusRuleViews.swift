import MiradorCore
import SwiftUI

// « Règles dans CLAUDE.md » : the rules Mirador offers to add to `~/.claude/CLAUDE.md`. « Suivi
// des tâches dans STATUS.md » has Claude keep a STATUS.md (« État du projet ») and its « En cours »
// sections (the gauges); « Lignes de fin des réponses », an option, has it end its replies with
// « Fait — À valider — Suite » (the summary under a session, « Réponse proposée »). The core reads
// the file and words each rule's state; nothing is written without a click. Réglages ›
// Intégrations shows them in full, the first launch as one step.

extension ClaudeRuleView {
    /// The shape of the state, as the row of Claude Code: done, to update, or not there yet.
    var glyphState: SessionState {
        switch state {
        case .upToDate, .personal: .review
        case .outdated, .unreadable: .error
        case .missing: .idle
        }
    }
}

extension StatusRuleView {
    /// « Suivi des tâches dans STATUS.md », shaped as the closing lines are.
    var statusFile: ClaudeRuleView {
        ClaudeRuleView(
            state: state, stateLabel: stateLabel, detail: detail, ruleText: ruleText,
            installLabel: installLabel, canRemove: canRemove)
    }
}

/// The state's shape and words: « Déjà en place », « Règle personnelle détectée »…
struct StatusRuleStateLine: View {
    let rule: ClaudeRuleView

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            StateGlyph(state: rule.glyphState, size: 11)
                .alignmentGuide(.firstTextBaseline) { $0[VerticalAlignment.center] + 4 }
            Text(rule.stateLabel)
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(Palette.ink)
            Text(rule.detail)
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink2)
                .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }
}

/// « Texte ajouté à CLAUDE.md », folded: the exact block, markers included, on `sunken`.
struct StatusRuleTextDisclosure: View {
    let text: String
    @State private var isOpen: Bool

    init(text: String, isOpen: Bool = false) {
        self.text = text
        _isOpen = State(initialValue: isOpen)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            Button {
                isOpen.toggle()
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 10, weight: .semibold))
                        .rotationEffect(.degrees(isOpen ? 90 : 0))
                        .frame(width: 10)
                        .accessibilityHidden(true)
                    Text(tr("Texte ajouté à CLAUDE.md"))
                        .font(.system(size: 12))
                }
                .foregroundStyle(Palette.ink2)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityValue(isOpen ? tr("Déplié") : tr("Replié"))
            if isOpen {
                Text(text)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(Palette.ink)
                    .lineSpacing(2)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
                    .padding(.vertical, Theme.Space.s2)
                    .padding(.horizontal, Theme.Space.s3)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous)))
            }
        }
    }
}

/// Réglages › Intégrations › « Règles dans CLAUDE.md » : each rule's state and buttons (each
/// one asks first), the file, then the text that would be written.
struct StatusRuleSection: View {
    let rule: StatusRuleView?
    var error: String?
    var showsText = false
    /// Asks before writing (`SettingsConfirmation`).
    let onAction: (SettingsConfirmation) -> Void

    var body: some View {
        ControlSection(title: tr("Règles dans CLAUDE.md")) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    if let rule {
                        ruleRow(.statusFile, title: SettingsIndex.statusRule.title, view: rule.statusFile, path: rule.path)
                            .settingsAnchor(.statusRule)
                        ruleRow(.closingLines, title: SettingsIndex.closingLinesRule.title, view: rule.closingLines, path: rule.path)
                            .settingsAnchor(.closingLinesRule)
                    } else {
                        SettingsRow {
                            SettingText(SettingsIndex.statusRule, subtitle: tr("Mirador ne peut pas lire ~/.claude/CLAUDE.md pour l’instant."))
                        }
                        .settingsAnchor(.statusRule)
                    }
                }
                if let error {
                    InlineError(text: error)
                }
                HelpText(rule?.backupNote ?? tr("Mirador ne modifie CLAUDE.md qu’après un clic, et le copie d’abord en CLAUDE.md.bak.<date>."))
                // « Pas encore ajoutée » already says it on the state line.
                if rule?.state != .missing {
                    HelpText(tr("Sans cette règle, Claude ne tient pas STATUS.md : pas d’état du projet sur la page d’un workspace, ni de jauge des tâches en cours."))
                }
            }
        }
    }

    /// A rule: its name, state, the file (first rule only), its text folded; « Retirer » and
    /// « Ajouter à CLAUDE.md » / « Mettre à jour » on the right.
    private func ruleRow(_ kind: ClaudeRule, title: String, view: ClaudeRuleView, path: String) -> some View {
        SettingsRow(alignment: .top) {
            VStack(alignment: .leading, spacing: 6) {
                Text(title)
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink)
                StatusRuleStateLine(rule: view)
                if kind == .statusFile {
                    Text(path)
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(Palette.ink3)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: 4, style: .continuous)))
                }
                StatusRuleTextDisclosure(text: view.ruleText, isOpen: showsText && kind == .statusFile)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: Theme.Space.s2) {
                if view.canRemove {
                    Button(tr("Retirer")) { onAction(.removeClaudeRule(kind, path: path)) }
                        .buttonStyle(.window(.secondary, size: .sm))
                }
                if let install = view.installLabel {
                    Button(install) {
                        onAction(.installClaudeRule(kind, path: path, isUpdate: view.state == .outdated))
                    }
                    .buttonStyle(.window(.ink, size: .sm))
                }
            }
            .fixedSize()
        }
    }
}

/// The first launch's step: what the rule does, its state, « Ajouter à CLAUDE.md » (written on
/// that click, a dated copy first), the closing lines as a box ticked by default, the text that
/// click writes, folded.
struct StatusRuleSetupStep: View {
    let rule: StatusRuleView
    var error: String?
    /// The rules to write, on « Ajouter à CLAUDE.md ».
    let onInstall: ([ClaudeRule]) -> Void
    var showsText = false
    @State private var withClosingLines = true

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s3) {
                Text(SettingsIndex.statusRule.title)
                    .font(.system(size: 12, weight: .medium))
                    .foregroundStyle(Palette.ink)
                Spacer(minLength: 0)
                if let install = installLabel {
                    Button(install) { onInstall(rulesToInstall) }
                        .buttonStyle(.window(.secondary, size: .sm))
                }
            }
            Text(tr("Une règle dans ~/.claude/CLAUDE.md fait tenir à Claude le STATUS.md de chaque repo et les étapes de la tâche en cours : l’état du projet et les jauges de Mirador en viennent."))
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink2)
                .fixedSize(horizontal: false, vertical: true)
            StatusRuleStateLine(rule: rule.statusFile)
            if rule.closingLines.installLabel != nil {
                closingLinesBox
            }
            if let error {
                InlineError(text: error)
            }
            StatusRuleTextDisclosure(text: textToWrite, isOpen: showsText)
            if installLabel != nil {
                Text(rule.backupNote)
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.vertical, Theme.Space.s3)
        .padding(.horizontal, 14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous)))
    }

    /// « Aussi les lignes de fin des réponses » : ticked, the same click writes them too.
    private var closingLinesBox: some View {
        Button {
            withClosingLines.toggle()
        } label: {
            HStack(alignment: .top, spacing: Theme.Space.s2) {
                CheckboxMark(isOn: withClosingLines)
                    .padding(.top, 1)
                VStack(alignment: .leading, spacing: 2) {
                    Text(tr("Aussi les lignes de fin des réponses"))
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(Palette.ink)
                    Text(tr("Claude finit ses réponses par « Fait — À valider — Suite » : le résumé sous la session et « Réponse proposée » en viennent. Retirables dans Réglages › Intégrations."))
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink2)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .padding(.top, 2)
        .accessibilityValue(withClosingLines ? tr("Coché") : tr("Non coché"))
    }

    /// The STATUS.md rule when it is to write, the closing lines when ticked and to write.
    private var rulesToInstall: [ClaudeRule] {
        var rules: [ClaudeRule] = []
        if rule.installLabel != nil { rules.append(.statusFile) }
        if withClosingLines, rule.closingLines.installLabel != nil { rules.append(.closingLines) }
        return rules
    }

    /// The STATUS.md rule's label (« Ajouter à CLAUDE.md », « Mettre à jour »), else the closing
    /// lines'; nil when the click would write nothing.
    private var installLabel: String? {
        guard !rulesToInstall.isEmpty else { return nil }
        return rule.installLabel ?? rule.closingLines.installLabel
    }

    /// What the click writes; the STATUS.md rule's text when it writes nothing.
    private var textToWrite: String {
        let blocks = rulesToInstall.map { $0 == .statusFile ? rule.ruleText : rule.closingLines.ruleText }
        return blocks.isEmpty ? rule.ruleText : blocks.joined(separator: "\n\n")
    }
}

import MiradorCore
import SwiftUI

// « Suivi des tâches dans STATUS.md » : the rule Mirador offers to add to `~/.claude/CLAUDE.md`
// so Claude keeps a STATUS.md (« État du projet ») and its « En cours » sections (the gauges).
// The core reads the file and words its state (`StatusRuleView`); nothing is written without a
// click. Réglages › Intégrations shows it in full, the first launch as one step.

extension StatusRuleView {
    /// The shape of the state, as the row of Claude Code: done, to update, or not there yet.
    var glyphState: SessionState {
        switch state {
        case .upToDate, .personal: .review
        case .outdated, .unreadable: .error
        case .missing: .idle
        }
    }
}

/// The state's shape and words: « Déjà en place », « Règle personnelle détectée »…
struct StatusRuleStateLine: View {
    let rule: StatusRuleView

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

/// Réglages › Intégrations › « Suivi des tâches dans STATUS.md » : the state, the file, the
/// buttons (each one asks first), then the text that would be written.
struct StatusRuleSection: View {
    let rule: StatusRuleView?
    var error: String?
    var showsText = false
    /// Asks before writing (`SettingsConfirmation`).
    let onAction: (SettingsConfirmation) -> Void

    var body: some View {
        ControlSection(title: SettingsIndex.statusRule.title) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    if let rule {
                        SettingsRow(alignment: .top) {
                            VStack(alignment: .leading, spacing: 6) {
                                Text(tr("Règle dans CLAUDE.md"))
                                    .font(.system(size: 13))
                                    .foregroundStyle(Palette.ink)
                                StatusRuleStateLine(rule: rule)
                                if let error {
                                    InlineError(text: error)
                                }
                                Text(rule.path)
                                    .font(.system(size: 11, design: .monospaced))
                                    .foregroundStyle(Palette.ink3)
                                    .lineLimit(1)
                                    .truncationMode(.middle)
                                    .padding(.horizontal, 6)
                                    .padding(.vertical, 2)
                                    .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: 4, style: .continuous)))
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            HStack(spacing: Theme.Space.s2) {
                                if rule.canRemove {
                                    Button(tr("Retirer")) { onAction(.removeStatusRule(path: rule.path)) }
                                        .buttonStyle(.window(.secondary, size: .sm))
                                }
                                if let install = rule.installLabel {
                                    Button(install) {
                                        onAction(.installStatusRule(path: rule.path, isUpdate: rule.state == .outdated))
                                    }
                                    .buttonStyle(.window(.ink, size: .sm))
                                }
                            }
                            .fixedSize()
                        }
                        .settingsAnchor(.statusRule)
                        SettingsRow {
                            StatusRuleTextDisclosure(text: rule.ruleText, isOpen: showsText)
                        }
                    } else {
                        SettingsRow {
                            SettingText(SettingsIndex.statusRule, subtitle: tr("Mirador ne peut pas lire ~/.claude/CLAUDE.md pour l’instant."))
                        }
                        .settingsAnchor(.statusRule)
                    }
                }
                HelpText(rule?.backupNote ?? tr("Mirador ne modifie CLAUDE.md qu’après un clic, et le copie d’abord en CLAUDE.md.bak.<date>."))
                // « Pas encore ajoutée » already says it on the state line.
                if rule?.state != .missing {
                    HelpText(tr("Sans cette règle, Claude ne tient pas STATUS.md : pas d’état du projet sur la page d’un workspace, ni de jauge des tâches en cours."))
                }
            }
        }
    }
}

/// The first launch's step: what the rule does, its state, « Ajouter à CLAUDE.md » (written on
/// that click, a dated copy first), the text folded.
struct StatusRuleSetupStep: View {
    let rule: StatusRuleView
    var error: String?
    let onInstall: () -> Void
    var showsText = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s3) {
                Text(SettingsIndex.statusRule.title)
                    .font(.system(size: 12, weight: .medium))
                    .foregroundStyle(Palette.ink)
                Spacer(minLength: 0)
                if let install = rule.installLabel {
                    Button(install, action: onInstall)
                        .buttonStyle(.window(.secondary, size: .sm))
                }
            }
            Text(tr("Une règle dans ~/.claude/CLAUDE.md fait tenir à Claude le STATUS.md de chaque repo et les étapes de la tâche en cours : l’état du projet et les jauges de Mirador en viennent."))
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink2)
                .fixedSize(horizontal: false, vertical: true)
            StatusRuleStateLine(rule: rule)
            if let error {
                InlineError(text: error)
            }
            StatusRuleTextDisclosure(text: rule.ruleText, isOpen: showsText)
            if rule.installLabel != nil {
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
}

import MiradorCore
import SwiftUI

// How freely a session works (Claude Code's permission modes), as the user picks it: in
// « Lancer »'s list for a new one, under the field for one running in Mirador. The words are the
// core's (`permission_modes`); Mirador passes the pick to Claude Code and answers nothing itself.

/// « Accès complet » beside a session's title: it asks for nothing. Grey, as « Ponctuelle »: the
/// signal color is for what waits.
struct FullAccessMark: View {
    var inNotch = false

    var body: some View {
        HStack(spacing: 4) {
            Image(systemName: "lock.open")
                .font(.system(size: 9, weight: .semibold))
                .accessibilityHidden(true)
            Text(tr("Accès complet"))
                .font(.system(size: 11, weight: .medium))
                .lineLimit(1)
        }
        .foregroundStyle(inNotch ? Palette.notchInk2 : Palette.ink2)
        .padding(.horizontal, 7)
        .frame(height: 18)
        .background(Capsule().strokeBorder(inNotch ? Palette.notchLine : Palette.line, lineWidth: 1))
        .fixedSize()
        .help(tr("Cette session travaille sans demander d’autorisation."))
        .accessibilityElement(children: .combine)
    }
}

/// « Autorisations » in « Lancer »'s list: Claude Code's own setting, then the modes, each with
/// what it means; greyed with its reason when Claude Code's settings turn it off.
struct PermissionModeRows: View {
    let options: [PermissionModeOption]
    let selected: PermissionModeKind?
    let onChoose: (PermissionModeKind?) -> Void

    var body: some View {
        ForEach(options, id: \.label) { option in
            let isOn = option.mode == selected
            PopupRow(isSelected: false, isEnabled: option.unavailable == nil, action: { onChoose(option.mode) }) {
                HStack(alignment: .top, spacing: 10) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(option.label)
                            .font(.system(size: 13))
                            .foregroundStyle(Palette.ink)
                        Text(option.unavailable ?? option.detail)
                            .font(.system(size: 11))
                            .foregroundStyle(Palette.ink3)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    Spacer(minLength: 8)
                    Image(systemName: "checkmark")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(Palette.ink2)
                        .frame(height: 18)
                        .opacity(isOn ? 1 : 0)
                        .accessibilityHidden(true)
                }
            }
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(isOn ? .isSelected : [])
        }
    }
}

/// Under the field once a mode is picked for the task: which one and what it means (for « Accès
/// complet », what the copy protects and what it does not), and the way back.
struct ChatModeLine: View {
    let option: PermissionModeOption
    let isInCopy: Bool
    let onReset: () -> Void

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            // Its room is kept: the text lines up with the copy's line above.
            Image(systemName: "lock.open")
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink2)
                .opacity(isFullAccess ? 1 : 0)
                .accessibilityHidden(true)
            Text(isFullAccess ? fullAccessNotice(inCopy: isInCopy) : "\(option.label) · \(option.detail)")
                .font(.calloutText)
                .foregroundStyle(isFullAccess ? Palette.ink : Palette.ink2)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 8)
            Button(tr("Retirer"), action: onReset)
                .buttonStyle(.window(.quiet, size: .sm))
                .fixedSize()
                .help(tr("Revenir au réglage de Claude Code"))
        }
        .settlesSmallText()
        .frame(minHeight: 24)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Autorisations"))
    }

    private var isFullAccess: Bool { option.mode == .fullAccess }
}

/// The mode of a session running in Mirador, and the list that changes it, even while Claude works.
/// « Autorisations : Auto », in words: a closed padlock would read as a mode that cannot be changed.
/// The open one is « Accès complet », which starts Claude Code again: between two turns only.
struct HostedModeMenu: View {
    let mode: PermissionModeKind?
    /// « Auto »; empty until Claude Code has told it.
    let label: String
    let options: [PermissionModeOption]
    var isWorking = false
    /// Claude waits for the user: not now.
    let isLocked: Bool
    let onChoose: (PermissionModeKind) -> Void
    /// « Auto » alone, where « Autorisations : Auto » has no room.
    private var isShort = false

    init(
        mode: PermissionModeKind?, label: String, options: [PermissionModeOption], isWorking: Bool = false,
        isLocked: Bool, onChoose: @escaping (PermissionModeKind) -> Void
    ) {
        (self.mode, self.label, self.options) = (mode, label, options)
        (self.isWorking, self.isLocked, self.onChoose) = (isWorking, isLocked, onChoose)
    }

    var short: Self {
        var menu = self
        menu.isShort = true
        return menu
    }

    var body: some View {
        Menu {
            ForEach(options, id: \.label) { option in
                if let other = option.mode {
                    Toggle(isOn: Binding(get: { other == mode }, set: { if $0 { onChoose(other) } })) {
                        Text(option.label)
                        Text(unavailable(option) ?? option.detail)
                    }
                    .disabled(unavailable(option) != nil)
                }
            }
        } label: {
            HStack(spacing: 4) {
                if mode == .fullAccess {
                    Image(systemName: "lock.open")
                        .font(.system(size: 9, weight: .semibold))
                        .accessibilityHidden(true)
                }
                Text(title)
                    .lineLimit(1)
                Image(systemName: "chevron.down")
                    .font(.system(size: 8, weight: .bold))
                    .accessibilityHidden(true)
            }
            .fixedSize()
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(ChipButtonStyle(isOn: false))
        .fixedSize()
        .disabled(isLocked)
        .help(isLocked
            ? tr("Claude attend ta réponse : le mode se change juste après")
            : tr("Mode d’autorisation de la session, changé tout de suite"))
        .accessibilityLabel(label.isEmpty ? tr("Autorisations") : tr("Autorisations : \(label)"))
    }

    private func unavailable(_ option: PermissionModeOption) -> String? {
        if let reason = option.unavailable { return reason }
        guard isWorking, option.mode == .fullAccess, mode != .fullAccess else { return nil }
        return tr("Une fois le tour de Claude fini")
    }

    private var title: String {
        if label.isEmpty { return tr("Autorisations") }
        return mode == .fullAccess || isShort ? label : tr("Autorisations : \(label)")
    }
}

/// « Accès complet » asked for a session already open: what it means, before it changes.
struct FullAccessQuestion: Equatable {
    let sessionId: String
    let notice: String
}

extension View {
    func fullAccessQuestion(
        _ question: Binding<FullAccessQuestion?>, onConfirm: @escaping (String) -> Void
    ) -> some View {
        alert(
            tr("Passer cette session en accès complet ?"),
            isPresented: Binding(get: { question.wrappedValue != nil }, set: { if !$0 { question.wrappedValue = nil } }),
            presenting: question.wrappedValue
        ) { asked in
            Button(tr("Passer en accès complet"), role: .destructive) { onConfirm(asked.sessionId) }
            Button(tr("Annuler"), role: .cancel) {}
        } message: { asked in
            Text(asked.notice)
        }
    }
}

import SwiftUI

/// The tool a session is held with, beside its title: « Codex ». Nothing for Claude Code's
/// (`agentLabel` is nil then). Grey, as « Ponctuelle »: the signal color is for what waits.
struct AgentMark: View {
    let name: String

    var body: some View {
        Text(name)
            .font(.system(size: 11, weight: .medium))
            .foregroundStyle(Palette.ink3)
            .lineLimit(1)
            .padding(.horizontal, 7)
            .frame(height: 18)
            .background(Capsule().strokeBorder(Palette.line, lineWidth: 1))
            .fixedSize()
            .help(tr("Session \(name) : lecture seule depuis Mirador."))
            .accessibilityLabel(tr("Session \(name)"))
    }
}

extension EnvironmentValues {
    /// Who answers in the conversation shown: « Claude », « Codex ».
    @Entry var chatSpeaker = "Claude"
}

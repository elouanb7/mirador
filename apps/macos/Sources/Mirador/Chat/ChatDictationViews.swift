import AppKit
import MiradorCore
import SwiftUI

/// The microphone of the composer's toolbar: starts a dictation (⇧⌘D, which nothing else uses
/// in Mirador nor in macOS), stops it while recording.
struct DictationButton: View {
    let dictation: DictationController
    var isEnabled = true
    let action: () -> Void

    static let shortcut = "⇧⌘D"

    var body: some View {
        ToolbarIconButton(
            label: label,
            isOn: dictation.phase != .idle && dictation.phase != .reviewing,
            isEnabled: isEnabled && dictation.phase != .transcribing,
            action: action
        ) {
            Image(systemName: dictation.isRecording ? "stop.fill" : "mic")
                .font(.system(size: dictation.isRecording ? 11 : 14))
                .symbolRenderingMode(.hierarchical)
                .foregroundStyle(Palette.ink2)
        }
        .keyboardShortcut("d", modifiers: [.command, .shift])
    }

    private var label: String {
        switch dictation.phase {
        case .recording: tr("Arrêter la dictée (\(Self.shortcut) ou Échap) : le texte va dans le champ")
        case .preparing: tr("Annuler la dictée (\(Self.shortcut))")
        case .transcribing: tr("Transcription en cours")
        case .idle, .reviewing: tr("Dicter (\(Self.shortcut)) : le texte va dans le champ, rien n’est envoyé")
        }
    }
}

/// Beside the microphone while a dictation runs: a quiet red dot, the time and the level while
/// recording; « Transcription… », « Relecture… » after.
struct DictationStatus: View {
    let dictation: DictationController

    var body: some View {
        switch dictation.phase {
        case .idle:
            EmptyView()
        case .preparing(let detail):
            busy(detail)
        case .recording(let since):
            HStack(spacing: 6) {
                Circle()
                    .fill(Palette.danger)
                    .frame(width: 6, height: 6)
                    .accessibilityHidden(true)
                DictationTimer(since: since)
                DictationMeter(dictation: dictation)
            }
            .padding(.horizontal, 6)
            .frame(height: 24)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(tr("Dictée en cours"))
        case .transcribing:
            busy(tr("Transcription…"))
        case .reviewing:
            busy(tr("Relecture…"))
        }
    }

    private func busy(_ text: String) -> some View {
        HStack(spacing: 6) {
            BusyIndicator(size: 10)
            Text(text)
                .font(.calloutText)
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
        }
        .padding(.horizontal, 6)
        .settlesSmallText()
        .frame(height: 24)
        .accessibilityElement(children: .combine)
    }
}

/// « 0:07 », once a second while recording.
private struct DictationTimer: View {
    let since: Date

    var body: some View {
        TimelineView(.periodic(from: since, by: 1)) { context in
            Text(Self.label(context.date.timeIntervalSince(since)))
                .font(.system(size: 12).monospacedDigit())
                .foregroundStyle(Palette.ink2)
        }
    }

    static func label(_ seconds: TimeInterval) -> String {
        let whole = max(0, Int(seconds))
        return String(format: "%d:%02d", whole / 60, whole % 60)
    }
}

/// Five bars that follow the voice (not a loop: still when silent).
private struct DictationMeter: View {
    let dictation: DictationController

    private static let weights: [Double] = [0.45, 0.8, 1, 0.7, 0.5]

    var body: some View {
        let level = dictation.level
        HStack(alignment: .center, spacing: 2) {
            ForEach(Self.weights.indices, id: \.self) { index in
                Capsule()
                    .fill(level > 0.05 ? Palette.ink2 : Palette.ink3)
                    .frame(width: 2, height: 3 + 11 * level * Self.weights[index])
            }
        }
        .frame(height: 14)
        .animation(.linear(duration: 0.08), value: level)
        .accessibilityHidden(true)
    }
}

/// Why the dictation stopped, under the composer: the sentence (triangle, `danger`), and the
/// button to Réglages Système or Clés API when that is where it is fixed.
struct DictationIssueLine: View {
    let issue: DictationIssue
    let onAction: (DictationIssue.Action) -> Void

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s3) {
            Label {
                Text(issue.message)
                    .fixedSize(horizontal: false, vertical: true)
            } icon: {
                Image(systemName: "exclamationmark.triangle")
                    .symbolRenderingMode(.hierarchical)
            }
            .font(.system(size: 11))
            .foregroundStyle(Palette.danger)
            .frame(maxWidth: .infinity, alignment: .leading)
            if let action = issue.action {
                Button(action.title) { onAction(action) }
                    .buttonStyle(.window(.quiet, size: .sm))
                    .fixedSize()
            }
        }
        .padding(.horizontal, 4)
        .accessibilityElement(children: .contain)
    }
}

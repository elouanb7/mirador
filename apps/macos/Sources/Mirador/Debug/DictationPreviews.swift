import MiradorCore
import SwiftUI

/// « Dictée » in the chat's previews: the recording (Apple's words in gray at the caret, the red
/// dot, the time, the level), the review under way, a refused microphone, a cloud engine's
/// transcription. No microphone, no engine: each controller is drawn at one moment.
extension WindowPreviews {
    @MainActor
    static func renderDictationPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        let now = WindowSample.now
        let conversations = ChatSamples.conversations(now: now)
        let messages = ChatSamples.messages(now: now)
        let portal = conversations[0]

        func panel(draft: String, dictation: DictationController) -> ChatPanel {
            ChatPanel(
                conversations: conversations,
                hasLoadedConversations: true,
                selection: .session(portal.sessionId),
                selected: portal,
                launched: nil,
                messages: messages,
                isLoadingMessages: false,
                usage: ChatSamples.usage(now: now),
                tokens: data.snapshot.sessions.first?.tokens,
                opensIn: "Cursor",
                now: now,
                composer: .followUp(isSending: false, outcome: nil),
                draft: .constant(draft),
                focusRequest: 0,
                actions: ChatActions(),
                tools: ChatComposerTools(info: ChatToolSamples.info()),
                dictation: dictation
            )
        }

        let typed = "Lance aussi les tests e2e du studio,"
        let recording = DictationController(
            previewPhase: .recording(since: Date().addingTimeInterval(-7)),
            level: 0.62,
            heard: "puis vérifie la migration 014 sur la base de dev")
        let reviewing = DictationController(previewPhase: .reviewing)
        let denied = DictationController(previewPhase: .idle, issue: .microphoneDenied)
        let cloud = DictationController(previewPhase: .transcribing)

        var shots: [(String, ChatPanel)] = [
            ("recording", panel(draft: typed, dictation: recording)),
            ("reviewing", panel(
                draft: typed + " puis vérifie la migration 014 sur la base de dév avec le compte studio",
                dictation: reviewing)),
        ]
        if scheme == .light {
            shots += [
                ("denied", panel(draft: "", dictation: denied)),
                ("transcribing", panel(draft: typed, dictation: cloud)),
            ]
        }
        for (name, chat) in shots {
            try write("window-chat-dictation-\(name)-\(suffix).png", scheme: scheme, to: directory) {
                ChatPreviewWindow(data: data, width: 1180, height: 820, panel: chat)
            }
        }
    }
}

/// The core's words for Réglages › Dictée, as `ffi/src/dictation.rs` sends them: no ElevenLabs
/// or Wispr key, no Anthropic key.
@MainActor
enum DictationSamples {
    static let setting = DictationSettingView(
        engines: [
            DictationEngineView(
                engine: .apple, name: "Apple sur le Mac",
                summary: "Gratuit, rien ne quitte le Mac",
                detail: "La reconnaissance vocale de macOS, sur l'appareil : gratuite, sans clé, rien ne quitte le Mac. Le texte s'écrit pendant la dictée.",
                available: true, key: nil),
            DictationEngineView(
                engine: .elevenLabs, name: "ElevenLabs Scribe",
                summary: "En ligne, l'audio part chez ElevenLabs",
                detail: "En ligne, le meilleur sur le français mêlé d'anglais. L'audio de chaque dictée part chez ElevenLabs ; le texte arrive à la fin. Clé ElevenLabs à enregistrer dans Clés API.",
                available: false, key: .elevenLabs),
            DictationEngineView(
                engine: .wisprFlow, name: "Wispr Flow",
                summary: "En ligne, l'audio part chez Wispr",
                detail: "En ligne. L'audio de chaque dictée part chez Wispr ; le texte arrive à la fin. Clé fournie par Wispr sur demande (accès entreprise). Clé Wispr Flow à enregistrer dans Clés API.",
                available: false, key: .wisprFlow),
        ],
        reviewTitle: "Relecture par Haiku",
        reviewDetail: "À la fin de la dictée, Claude Haiku corrige le texte : termes techniques et anglais, ponctuation, erreurs évidentes, sans reformuler ni rien ajouter. Annuler revient au texte brut. Clé Anthropic à enregistrer dans Clés API. Sans clé, rien n'est envoyé.",
        reviewAvailable: false,
        reviewActive: false,
        superwhisperNote: "Superwhisper n'a pas d'API : son propre raccourci écrit directement dans le champ de Mirador.",
        maxSeconds: 300)

    /// The two keys of the dictation in « Clés API ».
    static let keys: [ApiKeyView] = [
        ApiKeyView(
            kind: .elevenLabs, name: "ElevenLabs",
            usage: "Dictée",
            purpose: "L'audio de chaque dictée part chez ElevenLabs quand ce moteur est choisi.",
            saved: false, locked: false, status: "Aucune clé.", isAbsent: true,
            whereToGet: "https://elevenlabs.io/app/settings/api-keys"),
        ApiKeyView(
            kind: .wisprFlow, name: "Wispr Flow",
            usage: "Dictée",
            purpose: "L'audio de chaque dictée part chez Wispr quand ce moteur est choisi. Wispr donne la clé sur demande (accès entreprise).",
            saved: false, locked: false, status: "Aucune clé.", isAbsent: true,
            whereToGet: "https://api-docs.wisprflow.ai", getKeyLabel: "Demander l'accès"),
    ]
}

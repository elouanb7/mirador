import AppKit
import MiradorCore
import Observation

// « Dictée » in the chat's composer: the microphone button (or ⇧⌘D) records, the chosen engine
// turns the voice into text, the text goes into the field at the caret, and « Relecture par
// Haiku » may then correct it. Nothing is ever sent: the user sends with ↩, as any message.
// What does not depend on the screen is in the core (`core/src/dictation`): the cloud engines,
// the review, the settings' words. Apple's engine runs here, on the Mac.

// MARK: - What the core says

/// What a dictation needs to start: the engine of Réglages › Dictée, whether it can run, the
/// review, the longest recording.
struct DictationSetup: Equatable {
    var engine: DictationEngine
    /// Why the engine cannot run (a cloud engine without its key), in the core's words.
    var unavailable: String?
    /// The key to save, then.
    var missingKey: ApiKeyKind?
    /// « Relecture par Haiku » runs after each dictation (switched on, Anthropic key saved).
    var reviews: Bool
    var maxSeconds: UInt32
    /// The samples per second a cloud engine takes.
    var sampleRate: UInt32

    /// What the core says of Réglages › Dictée, for the engine chosen.
    init(engine: DictationEngine, setting: DictationSettingView, sampleRate: UInt32) {
        self.engine = engine
        let chosen = setting.engines.first { $0.engine == engine }
        let available = chosen?.available ?? (engine == .apple)
        unavailable = available ? nil : chosen?.detail
        missingKey = available ? nil : chosen?.key
        reviews = setting.reviewActive
        maxSeconds = setting.maxSeconds
        self.sampleRate = sampleRate
    }

    init(engine: DictationEngine, reviews: Bool, maxSeconds: UInt32 = 300, sampleRate: UInt32 = 16_000) {
        self.engine = engine
        self.reviews = reviews
        self.maxSeconds = maxSeconds
        self.sampleRate = sampleRate
    }
}

/// What the dictation asks of the core, off the main thread. `AppModel` answers through
/// `ChatModel`; the previews' models do not dictate.
@MainActor
protocol DictationServices: AnyObject {
    /// nil when the core has not started.
    func dictationSetup() async -> DictationSetup?
    /// A cloud engine's text for a recording (16-bit mono samples at `sampleRate`); the error
    /// in words.
    func transcribeDictation(_ audio: Data, language: String) async -> Result<String, ChatComposeError>
    /// « Relecture par Haiku »: the corrected text, or the raw one.
    func reviewDictation(_ text: String) async -> DictationReviewView
}

extension DictationServices {
    func dictationSetup() async -> DictationSetup? { nil }

    func transcribeDictation(_ audio: Data, language: String) async -> Result<String, ChatComposeError> {
        .failure(ChatComposeError(message: tr("Le cœur de Mirador n’a pas démarré.")))
    }

    func reviewDictation(_ text: String) async -> DictationReviewView {
        DictationReviewView(text: text, reviewed: false)
    }
}

// MARK: - The field

/// A dictated text as written in the field, for « Relecture par Haiku ».
struct DictatedText: Equatable {
    /// Where it was written (UTF-16), the spaces added around it included.
    var range: NSRange
    /// The spaces added so that it does not touch the words around it.
    var lead: String
    var trail: String
    /// What the engine gave.
    var raw: String

    var written: String { lead + raw + trail }
}

/// What the dictation writes into: the composer's text view (`ComposerTextView`).
@MainActor
protocol DictationField: AnyObject {
    /// Recording starts: the text will go at the caret; typing waits until it is in.
    func dictationBegan()
    /// The words heard so far (Apple's engine), in gray at the caret, not in the draft yet.
    func dictationShows(_ text: String)
    /// The gray words go; `text` is written in their place as if typed (one step of ⌘Z).
    /// nil: nothing is written. Returns where the text went.
    @discardableResult
    func dictationEnded(with text: String?) -> DictatedText?
    /// The reviewed text replaces the dictated one, if the user has not changed it meanwhile
    /// (one step of ⌘Z: back to the raw text).
    @discardableResult
    func dictationReviewed(_ dictated: DictatedText, text: String) -> Bool
}

/// Spaces around a dictated text, so that it does not touch the words around it.
enum DictationSplice {
    /// Characters a dictated text sticks to.
    private static let closing: Set<Character> = [",", ".", ";", ":", "!", "?", ")", "]", "}", "…", "»"]

    static func spaces(for text: String, before: Character?, after: Character?) -> (lead: String, trail: String) {
        guard let first = text.first, let last = text.last else { return ("", "") }
        let lead = before.map { !$0.isWhitespace && $0 != "(" && $0 != "«" && !closing.contains(first) } ?? false
        let trail = after.map { !$0.isWhitespace && !closing.contains($0) && !last.isWhitespace } ?? false
        return (lead ? " " : "", trail ? " " : "")
    }

    /// The text at the end of a draft, when the field is gone (the chat closed meanwhile).
    static func appended(_ text: String, to draft: String) -> String {
        let (lead, _) = spaces(for: text, before: draft.last, after: nil)
        return draft + lead + text
    }

    /// The segments of Apple's engine, one after the other (they carry their own spaces).
    static func joined(_ head: String, _ tail: String) -> String {
        guard let last = head.last, let first = tail.first else { return head + tail }
        return last.isWhitespace || first.isWhitespace ? head + tail : head + " " + tail
    }

    /// One line per paragraph the engine gave, spaces tidied.
    static func cleaned(_ text: String) -> String {
        text.split(whereSeparator: \.isNewline)
            .map { $0.split(whereSeparator: \.isWhitespace).joined(separator: " ") }
            .filter { !$0.isEmpty }
            .joined(separator: "\n")
    }
}

// MARK: - State

/// Where a dictation is.
enum DictationPhase: Equatable {
    case idle
    /// The microphone asked for, Apple's model loaded (« Téléchargement du modèle… »).
    case preparing(String)
    case recording(since: Date)
    /// The recording with the engine (a cloud engine; Apple's own finishing its last words).
    case transcribing
    /// « Relecture par Haiku » on the text written.
    case reviewing
}

/// Why a dictation stopped, under the field: a sentence, and where to fix it.
struct DictationIssue: Error, Equatable {
    enum Action: Equatable {
        /// Réglages Système › Confidentialité et sécurité, on the permission.
        case systemSettings(URL)
        /// Réglages › Clés API, on the key.
        case apiKey(ApiKeyKind)

        var title: String {
            switch self {
            case .systemSettings: tr("Ouvrir Réglages Système")
            case .apiKey: tr("Clés API")
            }
        }
    }

    let message: String
    var action: Action? = nil

    static var microphoneDenied: DictationIssue { DictationIssue(
        message: tr("Micro refusé à Mirador. L’autorisation se donne dans Réglages Système › Confidentialité et sécurité › Micro."),
        action: .systemSettings(Microphone.settingsURL)) }

    static var speechDenied: DictationIssue { DictationIssue(
        message: tr("Reconnaissance vocale refusée à Mirador. L’autorisation se donne dans Réglages Système › Confidentialité et sécurité › Reconnaissance vocale."),
        action: .systemSettings(Microphone.speechSettingsURL)) }

    static var nothingHeard: DictationIssue { DictationIssue(message: tr("Aucune parole reconnue.")) }
    static var noCore: DictationIssue { DictationIssue(message: tr("Le cœur de Mirador n’a pas démarré.")) }
}

/// One dictation, from the button to the text in the field.
@MainActor
private final class DictationRun {
    /// The field it writes into; nil once it went away (then the text goes to `fallback`).
    weak var field: (any DictationField)?
    let services: any DictationServices
    /// Adds the text at the end of the draft the dictation was for.
    let fallback: (String) -> Void
    var setup: DictationSetup?
    var recorder: (any DictationRecorder)?
    var task: Task<Void, Never>?
    var limit: Task<Void, Never>?

    init(field: (any DictationField)?, services: any DictationServices, fallback: @escaping (String) -> Void) {
        self.field = field
        self.services = services
        self.fallback = fallback
    }
}

/// The chat's dictation (owned by `ChatState`): one at a time, in the composer shown. Only a
/// click or ⇧⌘D starts it; the text goes into the field and nothing is sent.
@MainActor
@Observable
final class DictationController {
    private(set) var phase: DictationPhase = .idle
    /// The microphone's loudness, 0 to 1, while recording (read by the meter only).
    private(set) var level: Double = 0
    /// Why the last dictation stopped; cleared by the next one or by typing.
    var issue: DictationIssue?

    /// The composer's field, registered by it.
    @ObservationIgnored weak var field: (any DictationField)?
    @ObservationIgnored private var run: DictationRun?

    init() {}

    /// Previews: the gray words heard so far, drawn in the static field.
    @ObservationIgnored private(set) var previewText: String?

    /// Previews: a dictation drawn at one moment.
    init(previewPhase: DictationPhase, level: Double = 0, heard: String? = nil, issue: DictationIssue? = nil) {
        phase = previewPhase
        self.level = level
        previewText = heard
        self.issue = issue
    }

    var isRecording: Bool {
        if case .recording = phase { return true }
        return false
    }

    /// Recording or waiting for its text: the field holds its text until the dictated one is in.
    var holdsField: Bool {
        switch phase {
        case .preparing, .recording, .transcribing: true
        case .idle, .reviewing: false
        }
    }

    /// The microphone button and ⇧⌘D: starts, or stops and writes. `fallback` adds the text to
    /// the draft when the field is gone by then.
    func toggle(services: any DictationServices, fallback: @escaping (String) -> Void) {
        switch phase {
        case .idle, .reviewing: start(services: services, fallback: fallback)
        case .recording: stop()
        case .preparing: cancel()
        case .transcribing: break
        }
    }

    /// Échap, the button, the time limit: the recording stops and its text is written.
    func stop() {
        guard isRecording, let run, let recorder = run.recorder, let setup = run.setup else { return }
        run.limit?.cancel()
        phase = .transcribing
        level = 0
        run.task = Task { await self.finish(run, recorder: recorder, setup: setup) }
    }

    /// Everything dropped: the recording, the gray words, the review under way (the raw text
    /// stays).
    func cancel() {
        guard let run else { return }
        run.limit?.cancel()
        run.task?.cancel()
        run.recorder?.cancel()
        run.field?.dictationEnded(with: nil)
        close(run)
    }

    /// The composer goes away (the chat closes, another conversation shows): the recording
    /// stops, its text goes to the draft it was for.
    func detach() {
        guard let run else { return }
        run.field?.dictationEnded(with: nil)
        run.field = nil
        switch phase {
        case .recording: stop()
        case .preparing: cancel()
        case .idle, .transcribing, .reviewing: break
        }
    }

    // MARK: Steps

    private func start(services: any DictationServices, fallback: @escaping (String) -> Void) {
        cancel()
        issue = nil
        let run = DictationRun(field: field, services: services, fallback: fallback)
        self.run = run
        phase = .preparing(tr("Ouverture du micro…"))
        run.task = Task { await self.prepare(run) }
    }

    private func prepare(_ run: DictationRun) async {
        guard let setup = await run.services.dictationSetup() else { return fail(run, .noCore) }
        guard isCurrent(run) else { return }
        if let reason = setup.unavailable {
            return fail(run, DictationIssue(message: reason, action: setup.missingKey.map { .apiKey($0) }))
        }
        guard await Microphone.authorize() else { return fail(run, .microphoneDenied) }
        guard isCurrent(run) else { return }
        let recorder: any DictationRecorder
        do {
            switch setup.engine {
            case .apple:
                recorder = try await AppleDictation.recorder(locale: DictationLanguage.locale) { [weak self] in
                    guard let self, self.isCurrent(run) else { return }
                    self.phase = .preparing(tr("Téléchargement du modèle de dictée…"))
                }
            case .elevenLabs, .wisprFlow:
                recorder = SampleRecorder(sampleRate: Double(setup.sampleRate))
            }
        } catch let issue as DictationIssue {
            return fail(run, issue)
        } catch {
            return fail(run, DictationIssue(message: tr("Dictée impossible : \(error.localizedDescription)")))
        }
        guard isCurrent(run), !Task.isCancelled else {
            recorder.cancel()
            return
        }
        run.setup = setup
        run.recorder = recorder
        run.field?.dictationBegan()
        do {
            try await recorder.start(
                onLevel: { [weak self] level in
                    guard let self, self.isCurrent(run), self.isRecording else { return }
                    self.level = level
                },
                onText: { [weak run] text in run?.field?.dictationShows(text) }
            )
        } catch let issue as DictationIssue {
            return fail(run, issue)
        } catch {
            return fail(run, DictationIssue(message: tr("Micro indisponible : \(error.localizedDescription)")))
        }
        // Cancelled while the microphone opened: `cancel` stopped the recorder already, or will.
        guard isCurrent(run) else {
            recorder.cancel()
            return
        }
        phase = .recording(since: Date())
        let seconds = Double(setup.maxSeconds)
        run.limit = Task { [weak self] in
            try? await Task.sleep(for: .seconds(seconds))
            guard !Task.isCancelled, let self, self.isCurrent(run) else { return }
            self.stop()
        }
    }

    private func finish(_ run: DictationRun, recorder: any DictationRecorder, setup: DictationSetup) async {
        let heard: String
        switch await recorder.stop() {
        case .text(let text):
            heard = text
        case .audio(let samples):
            let result = await run.services.transcribeDictation(samples, language: DictationLanguage.identifier)
            guard isCurrent(run) else { return }
            switch result {
            case .success(let text):
                heard = text
            case .failure(let error):
                let key = Self.key(of: setup.engine)
                let action: DictationIssue.Action? = error.message.contains(tr("Clés API")) ? key.map { .apiKey($0) } : nil
                return fail(run, DictationIssue(message: error.message, action: action))
            }
        case .failure(let issue):
            return fail(run, issue)
        }
        guard isCurrent(run) else { return }
        let text = DictationSplice.cleaned(heard)
        guard !text.isEmpty else { return fail(run, .nothingHeard) }
        let dictated: DictatedText?
        if let field = run.field {
            dictated = field.dictationEnded(with: text)
        } else {
            run.fallback(text)
            dictated = nil
        }
        guard setup.reviews, let dictated else { return close(run) }
        phase = .reviewing
        let review = await run.services.reviewDictation(text)
        guard isCurrent(run), !Task.isCancelled else { return }
        if review.reviewed, review.text != text {
            run.field?.dictationReviewed(dictated, text: review.text)
        }
        close(run)
    }

    // MARK: Helpers

    private func isCurrent(_ run: DictationRun) -> Bool { self.run === run }

    private func fail(_ run: DictationRun, _ issue: DictationIssue) {
        guard isCurrent(run) else { return }
        run.limit?.cancel()
        run.recorder?.cancel()
        run.field?.dictationEnded(with: nil)
        self.issue = issue
        close(run)
    }

    private func close(_ run: DictationRun) {
        guard isCurrent(run) else { return }
        self.run = nil
        phase = .idle
        level = 0
    }

    private static func key(of engine: DictationEngine) -> ApiKeyKind? {
        switch engine {
        case .apple: nil
        case .elevenLabs: .elevenLabs
        case .wisprFlow: .wisprFlow
        }
    }
}

/// The language dictated: the system's first one (Mirador's own when one is chosen in Réglages ›
/// Général › Langue), English when Apple's engine does not know it (decided in `AppleDictation`).
enum DictationLanguage {
    static var identifier: String { Locale.preferredLanguages.first ?? "en-US" }
    static var locale: Locale { Locale(identifier: identifier) }
}

/// The microphone permission (TCC), asked on the first dictation only.
enum Microphone {
    static let settingsURL = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")!
    static let speechSettingsURL = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_SpeechRecognition")!

    /// Refused once in Réglages Système: the dictation cannot ask again.
    static var isDenied: Bool { MicrophoneAccess.isDenied }

    /// Asks when macOS has not asked yet; true when allowed.
    static func authorize() async -> Bool { await MicrophoneAccess.authorize() }

    static func openSettings(_ url: URL = settingsURL) {
        NSWorkspace.shared.open(url)
    }
}

import AVFoundation
import Speech

// The microphone and Apple's engine for « Dictée ». Apple's engine (SpeechAnalyzer and
// SpeechTranscriber, on the Mac) writes as it hears; where it is missing, SFSpeechRecognizer on
// the Mac takes over. The cloud engines get the whole recording once it stops (16-bit mono
// samples), sent by the core. Nothing records without a click or ⇧⌘D.

/// What a recording gives when it stops.
enum DictationCapture {
    /// Apple's engine: the text heard.
    case text(String)
    /// For a cloud engine: 16-bit mono samples, little-endian.
    case audio(Data)
    case failure(DictationIssue)
}

/// A recording under way.
@MainActor
protocol DictationRecorder: AnyObject {
    /// Starts the microphone. `onLevel` (0 to 1) and `onText` (the words heard so far, Apple's
    /// engine only) come on the main thread.
    func start(onLevel: @escaping (Double) -> Void, onText: @escaping (String) -> Void) async throws
    func stop() async -> DictationCapture
    /// Drops everything; harmless after `stop`.
    func cancel()
}

// MARK: - Apple's engine

@MainActor
enum AppleDictation {
    /// English when Apple's engine does not know the system's language.
    static let fallbackLocale = Locale(identifier: "en-US")

    /// A recorder with Apple's engine for `locale`: SpeechAnalyzer, its model downloaded first
    /// when missing (`onDownload` says so); SFSpeechRecognizer on the Mac when it cannot run.
    static func recorder(locale wanted: Locale, onDownload: @escaping () -> Void) async throws -> any DictationRecorder {
        guard SpeechTranscriber.isAvailable, let locale = await transcriberLocale(wanted) else {
            return try await SystemSpeechRecorder.make(locale: wanted)
        }
        let transcriber = SpeechTranscriber(
            locale: locale, transcriptionOptions: [], reportingOptions: [.volatileResults], attributeOptions: [])
        switch await AssetInventory.status(forModules: [transcriber]) {
        case .installed:
            break
        case .unsupported:
            return try await SystemSpeechRecorder.make(locale: wanted)
        default:
            onDownload()
            do {
                if let request = try await AssetInventory.assetInstallationRequest(supporting: [transcriber]) {
                    try await request.downloadAndInstall()
                }
            } catch {
                throw DictationIssue(message: tr("Le modèle de dictée d’Apple n’a pas pu être téléchargé : \(error.localizedDescription)"))
            }
        }
        guard let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [transcriber]) else {
            return try await SystemSpeechRecorder.make(locale: wanted)
        }
        return AnalyzerRecorder(transcriber: transcriber, format: format)
    }

    private static func transcriberLocale(_ wanted: Locale) async -> Locale? {
        if let locale = await SpeechTranscriber.supportedLocale(equivalentTo: wanted) { return locale }
        return await SpeechTranscriber.supportedLocale(equivalentTo: fallbackLocale)
    }
}

/// SpeechAnalyzer with SpeechTranscriber: the words heard so far (volatile), then each segment
/// once final.
@MainActor
private final class AnalyzerRecorder: DictationRecorder {
    private let transcriber: SpeechTranscriber
    private let format: AVAudioFormat
    private let analyzer: SpeechAnalyzer
    private let microphone = MicrophoneTap()
    private var input: AsyncStream<AnalyzerInput>.Continuation?
    private var reader: Task<String, Never>?
    private var onLevel: ((Double) -> Void)?

    init(transcriber: SpeechTranscriber, format: AVAudioFormat) {
        self.transcriber = transcriber
        self.format = format
        analyzer = SpeechAnalyzer(modules: [transcriber])
    }

    func start(onLevel: @escaping (Double) -> Void, onText: @escaping (String) -> Void) async throws {
        self.onLevel = onLevel
        guard let converter = SampleConverter(from: microphone.format, to: format) else {
            throw DictationIssue(message: tr("Le son du micro n’est pas lisible par la dictée d’Apple."))
        }
        let (stream, input) = AsyncStream.makeStream(of: AnalyzerInput.self)
        self.input = input
        let results = transcriber.results
        reader = Task { @MainActor in
            var finals = ""
            do {
                for try await result in results {
                    let text = String(result.text.characters)
                    if result.isFinal {
                        finals = DictationSplice.joined(finals, text)
                        onText(finals)
                    } else {
                        onText(DictationSplice.joined(finals, text))
                    }
                }
            } catch {
                // The analysis was cancelled: what was final stays.
            }
            return finals
        }
        try await analyzer.start(inputSequence: stream)
        try microphone.start { [weak self] buffer in
            if let converted = converter.convert(buffer) {
                input.yield(AnalyzerInput(buffer: converted))
            }
            let level = AudioLevel.of(buffer)
            Task { @MainActor in self?.onLevel?(level) }
        }
    }

    func stop() async -> DictationCapture {
        microphone.stop()
        input?.finish()
        do {
            try await analyzer.finalizeAndFinishThroughEndOfInput()
        } catch {
            reader?.cancel()
        }
        return .text(await reader?.value ?? "")
    }

    func cancel() {
        microphone.stop()
        input?.finish()
        reader?.cancel()
        let analyzer = analyzer
        Task { await analyzer.cancelAndFinishNow() }
    }
}

/// SFSpeechRecognizer on the Mac (`requiresOnDeviceRecognition`), where SpeechAnalyzer cannot
/// run. It needs the speech recognition permission, asked on the first dictation.
@MainActor
private final class SystemSpeechRecorder: DictationRecorder {
    static func make(locale wanted: Locale) async throws -> SystemSpeechRecorder {
        let recognizer = [wanted, AppleDictation.fallbackLocale].lazy
            .compactMap { SFSpeechRecognizer(locale: $0) }
            .first { $0.supportsOnDeviceRecognition }
        guard let recognizer else {
            throw DictationIssue(message: tr("La dictée d’Apple n’est pas disponible sur ce Mac pour cette langue."))
        }
        guard await SpeechAccess.authorize() else { throw DictationIssue.speechDenied }
        return SystemSpeechRecorder(recognizer: recognizer)
    }

    private let recognizer: SFSpeechRecognizer
    private let request = SFSpeechAudioBufferRecognitionRequest()
    private let microphone = MicrophoneTap()
    private var task: SFSpeechRecognitionTask?
    private var latest = ""
    private var isFinal = false
    private var waiting: CheckedContinuation<Void, Never>?
    private var onText: ((String) -> Void)?
    private var onLevel: ((Double) -> Void)?

    private init(recognizer: SFSpeechRecognizer) {
        self.recognizer = recognizer
    }

    func start(onLevel: @escaping (Double) -> Void, onText: @escaping (String) -> Void) async throws {
        self.onLevel = onLevel
        self.onText = onText
        request.requiresOnDeviceRecognition = true
        request.shouldReportPartialResults = true
        request.addsPunctuation = true
        task = Self.recognize(recognizer, request) { [weak self] text, isFinal in
            Task { @MainActor in self?.receive(text, isFinal: isFinal) }
        }
        let feed = UncheckedBox(request)
        try microphone.start { [weak self] buffer in
            feed.value.append(buffer)
            let level = AudioLevel.of(buffer)
            Task { @MainActor in self?.onLevel?(level) }
        }
    }

    func stop() async -> DictationCapture {
        microphone.stop()
        request.endAudio()
        if !isFinal {
            await withCheckedContinuation { continuation in
                waiting = continuation
                // The last words come within a second or two; never wait for ever.
                Task { @MainActor [weak self] in
                    try? await Task.sleep(for: .seconds(5))
                    self?.resume()
                }
            }
        }
        return .text(latest)
    }

    func cancel() {
        microphone.stop()
        task?.cancel()
        resume()
    }

    private func receive(_ text: String?, isFinal: Bool) {
        if let text {
            latest = text
            onText?(text)
        }
        if isFinal {
            self.isFinal = true
            resume()
        }
    }

    private func resume() {
        waiting?.resume()
        waiting = nil
    }

    /// The handler is called on the recognizer's queue: formed out of the main actor.
    nonisolated private static func recognize(
        _ recognizer: SFSpeechRecognizer,
        _ request: SFSpeechAudioBufferRecognitionRequest,
        handler: @escaping @Sendable (String?, Bool) -> Void
    ) -> SFSpeechRecognitionTask {
        recognizer.recognitionTask(with: request) { result, error in
            handler(result?.bestTranscription.formattedString, (result?.isFinal ?? false) || error != nil)
        }
    }
}

// MARK: - Cloud engines

/// The recording for a cloud engine: 16-bit mono samples at the core's rate, kept until it
/// stops, then sent whole by the core.
@MainActor
final class SampleRecorder: DictationRecorder {
    private let sampleRate: Double
    private let microphone = MicrophoneTap()
    private let samples = SampleBuffer()
    private var onLevel: ((Double) -> Void)?

    init(sampleRate: Double) {
        self.sampleRate = sampleRate
    }

    func start(onLevel: @escaping (Double) -> Void, onText: @escaping (String) -> Void) async throws {
        self.onLevel = onLevel
        guard let output = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: sampleRate, channels: 1, interleaved: true),
              let converter = SampleConverter(from: microphone.format, to: output)
        else {
            throw DictationIssue(message: tr("Le son du micro n’est pas lisible."))
        }
        let samples = samples
        try microphone.start { [weak self] buffer in
            if let converted = converter.convert(buffer) { samples.append(converted) }
            let level = AudioLevel.of(buffer)
            Task { @MainActor in self?.onLevel?(level) }
        }
    }

    func stop() async -> DictationCapture {
        microphone.stop()
        return .audio(samples.take())
    }

    func cancel() {
        microphone.stop()
        _ = samples.take()
    }
}

// MARK: - Microphone

/// The microphone through AVAudioEngine. Not on the main actor: the tap's block is called on
/// the audio thread, and must not be formed on the main actor.
final class MicrophoneTap: @unchecked Sendable {
    private let engine = AVAudioEngine()
    private let lock = NSLock()
    private var isRunning = false

    /// The microphone's own format.
    var format: AVAudioFormat { engine.inputNode.outputFormat(forBus: 0) }

    /// Each buffer goes to `onBuffer`, on the audio thread.
    func start(onBuffer: @escaping @Sendable (AVAudioPCMBuffer) -> Void) throws {
        let input = engine.inputNode
        let format = input.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0 else {
            throw DictationIssue(message: tr("Aucun micro disponible."))
        }
        input.installTap(onBus: 0, bufferSize: 4096, format: format) { buffer, _ in
            onBuffer(buffer)
        }
        engine.prepare()
        do {
            try engine.start()
        } catch {
            input.removeTap(onBus: 0)
            throw error
        }
        lock.withLock { isRunning = true }
    }

    func stop() {
        let wasRunning = lock.withLock { () -> Bool in
            defer { isRunning = false }
            return isRunning
        }
        guard wasRunning else { return }
        engine.inputNode.removeTap(onBus: 0)
        engine.stop()
    }
}

/// From the microphone's format to the engine's (rate, sample type, one channel).
final class SampleConverter: @unchecked Sendable {
    private let converter: AVAudioConverter
    private let output: AVAudioFormat

    init?(from input: AVAudioFormat, to output: AVAudioFormat) {
        guard let converter = AVAudioConverter(from: input, to: output) else { return nil }
        converter.downmix = true
        self.converter = converter
        self.output = output
    }

    func convert(_ buffer: AVAudioPCMBuffer) -> AVAudioPCMBuffer? {
        let ratio = output.sampleRate / buffer.format.sampleRate
        let capacity = AVAudioFrameCount((Double(buffer.frameLength) * ratio).rounded(.up)) + 32
        guard let converted = AVAudioPCMBuffer(pcmFormat: output, frameCapacity: capacity) else { return nil }
        let feed = OneBuffer(buffer)
        var error: NSError?
        let status = converter.convert(to: converted, error: &error) { _, inputStatus in
            feed.next(inputStatus)
        }
        guard status != .error, error == nil, converted.frameLength > 0 else { return nil }
        return converted
    }
}

/// Hands one buffer to the converter, then « no data now » (the stream goes on).
private final class OneBuffer: @unchecked Sendable {
    private var buffer: AVAudioPCMBuffer?

    init(_ buffer: AVAudioPCMBuffer) {
        self.buffer = buffer
    }

    func next(_ status: UnsafeMutablePointer<AVAudioConverterInputStatus>) -> AVAudioBuffer? {
        guard let buffer else {
            status.pointee = .noDataNow
            return nil
        }
        self.buffer = nil
        status.pointee = .haveData
        return buffer
    }
}

/// The samples of a recording, appended on the audio thread.
final class SampleBuffer: @unchecked Sendable {
    private let lock = NSLock()
    private var data = Data()

    func append(_ buffer: AVAudioPCMBuffer) {
        guard let channel = buffer.int16ChannelData?[0], buffer.frameLength > 0 else { return }
        let samples = UnsafeBufferPointer(start: channel, count: Int(buffer.frameLength))
        lock.withLock { data.append(samples) }
    }

    func take() -> Data {
        lock.withLock {
            defer { data = Data() }
            return data
        }
    }
}

/// The loudness of a buffer, 0 (−50 dB and below) to 1 (0 dB), for the meter.
enum AudioLevel {
    static func of(_ buffer: AVAudioPCMBuffer) -> Double {
        guard let channel = buffer.floatChannelData?[0], buffer.frameLength > 0 else { return 0 }
        let count = Int(buffer.frameLength)
        var sum: Float = 0
        for index in 0..<count {
            sum += channel[index] * channel[index]
        }
        let decibels = 20 * log10(max(sqrt(sum / Float(count)), 1e-6))
        return Double(min(max((decibels + 50) / 50, 0), 1))
    }
}

/// A value handed to the audio thread as is (the speech request takes buffers from any thread).
private final class UncheckedBox<Value>: @unchecked Sendable {
    let value: Value

    init(_ value: Value) {
        self.value = value
    }
}

// MARK: - Permissions

/// The microphone permission (TCC).
enum MicrophoneAccess {
    static var isDenied: Bool {
        let status = AVCaptureDevice.authorizationStatus(for: .audio)
        return status == .denied || status == .restricted
    }

    /// Asks when macOS has not asked yet; true when allowed.
    static func authorize() async -> Bool {
        switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .authorized: return true
        case .notDetermined: return await AVCaptureDevice.requestAccess(for: .audio)
        default: return false
        }
    }
}

/// The speech recognition permission, for SFSpeechRecognizer only.
enum SpeechAccess {
    static func authorize() async -> Bool {
        let status = SFSpeechRecognizer.authorizationStatus()
        if status != .notDetermined { return status == .authorized }
        return await withCheckedContinuation { continuation in
            SFSpeechRecognizer.requestAuthorization { continuation.resume(returning: $0 == .authorized) }
        }
    }
}

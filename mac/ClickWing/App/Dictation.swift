import AVFoundation
import Speech
import Synchronization

/// Apple's speech recognition on this Mac, from the microphone. Nothing is written to disk and
/// nothing is sent (spec: Speech).
enum Dictation {
    enum Failed: LocalizedError {
        case noModel, noMicrophone, stuck

        var errorDescription: String? {
            switch self {
            case .noModel: "The speech model is not on this Mac. Download it in Settings, under Privacy."
            case .noMicrophone: "This Mac has no microphone that ClickWing can use."
            case .stuck: "The speech model did not answer. Try again."
            }
        }
    }

    /// Nil when macOS has no model for this Mac's language.
    static func transcriber() async -> SpeechTranscriber? {
        guard SpeechTranscriber.isAvailable, let locale = await SpeechTranscriber.supportedLocale(equivalentTo: .current)
        else { return nil }
        return SpeechTranscriber(locale: locale, preset: .progressiveTranscription)
    }

    @concurrent static func open(heard: @escaping @Sendable (String) -> Void) async throws -> PushToTalk.Ear {
        let writing = try await Writing(heard: heard)
        let microphone = try Microphone(format: writing.format) { writing.add($0) }
        do {
            try await writing.start()
        } catch {
            microphone.close()
            throw error
        }
        return PushToTalk.Ear(
            finish: {
                // The last word is still on its way when the keys come up.
                try? await Task.sleep(for: .milliseconds(100))
                microphone.close()
                return try await writing.finish()
            },
            cancel: {
                microphone.close()
                await writing.cancel()
            })
    }

    /// Sound to text.
    final class Writing: Sendable {
        private let analyzer: SpeechAnalyzer
        private let transcriber: SpeechTranscriber
        let format: AVAudioFormat
        private let sound: AsyncStream<AnalyzerInput>
        private let input: AsyncStream<AnalyzerInput>.Continuation
        private let text: Task<String, any Error>
        private let gotSound = Atomic(false)

        init(heard: @escaping @Sendable (String) -> Void) async throws {
            guard let transcriber = await Dictation.transcriber(),
                await AssetInventory.status(forModules: [transcriber]) == .installed,
                let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [transcriber])
            else { throw Failed.noModel }
            (self.transcriber, self.format) = (transcriber, format)
            // It stays loaded for a while, so the next request starts faster.
            analyzer = SpeechAnalyzer(modules: [transcriber], options: .init(priority: .userInitiated, modelRetention: .lingering))
            (sound, input) = AsyncStream<AnalyzerInput>.makeStream()
            text = Task {
                var sure = ""
                for try await result in transcriber.results {
                    let part = String(result.text.characters)
                    if result.isFinal { sure += part }
                    heard(result.isFinal ? sure : sure + part)
                }
                return sure
            }
        }

        /// Sound added before this is kept for it.
        func start() async throws { try await analyzer.start(inputSequence: sound) }

        func add(_ sound: AnalyzerInput) {
            gotSound.store(true, ordering: .relaxed)
            input.yield(sound)
        }

        func finish() async throws -> String {
            // Without any sound, as after a tap on the keys, the analyzer would never finish.
            guard gotSound.load(ordering: .relaxed) else {
                await cancel()
                return ""
            }
            input.finish()
            let late = Task {
                try await Task.sleep(for: .seconds(5))
                await cancel()
            }
            defer { late.cancel() }
            do {
                try await analyzer.finalizeAndFinishThroughEndOfInput()
                return try await text.value
            } catch is CancellationError { throw Failed.stuck }
        }

        func cancel() async {
            input.finish()
            text.cancel()
            await analyzer.cancelAndFinishNow()
        }
    }

    /// The microphone, open from `init` to `close`.
    final class Microphone: @unchecked Sendable {
        private let engine = AVAudioEngine()

        init(format: AVAudioFormat, each: @escaping @Sendable (AnalyzerInput) -> Void) throws {
            let own = engine.inputNode.outputFormat(forBus: 0)
            // Without a microphone the rate is zero, and a tap on it would end the app.
            guard own.sampleRate > 0, own.channelCount > 0, let converter = Converter(from: own, to: format)
            else { throw Failed.noMicrophone }
            engine.inputNode.installTap(onBus: 0, bufferSize: 4096, format: own) { buffer, _ in
                if let sound = converter.convert(buffer) { each(AnalyzerInput(buffer: sound)) }
            }
            engine.prepare()
            do { try engine.start() } catch {
                close()
                throw error
            }
        }

        func close() {
            engine.inputNode.removeTap(onBus: 0)
            engine.stop()
        }
    }

    /// Sound in the form the speech model takes. Used by one thread at a time.
    final class Converter: @unchecked Sendable {
        private let converter: AVAudioConverter

        init?(from: AVAudioFormat, to: AVAudioFormat) {
            guard let converter = AVAudioConverter(from: from, to: to) else { return nil }
            converter.primeMethod = .none
            self.converter = converter
        }

        func convert(_ buffer: AVAudioPCMBuffer) -> AVAudioPCMBuffer? {
            let ratio = converter.outputFormat.sampleRate / converter.inputFormat.sampleRate
            let room = AVAudioFrameCount((Double(buffer.frameLength) * ratio).rounded(.up)) + 16
            guard let out = AVAudioPCMBuffer(pcmFormat: converter.outputFormat, frameCapacity: room) else { return nil }
            nonisolated(unsafe) var next: AVAudioPCMBuffer? = buffer
            let status = converter.convert(to: out, error: nil) { _, status in
                defer { next = nil }
                status.pointee = next == nil ? .noDataNow : .haveData
                return next
            }
            return status == .error || out.frameLength == 0 ? nil : out
        }
    }
}

import AVFoundation
import Speech
import Synchronization

/// Apple's speech recognition on this Mac, from the microphone. Nothing is written to disk and
/// nothing is sent (spec: Speech).
enum Dictation {
    enum Failed: LocalizedError {
        case noModel, noMicrophone, noSound, stuck

        var errorDescription: String? {
            switch self {
            case .noModel: "The speech model is not on this Mac. Download it in Settings, under Privacy."
            case .noMicrophone: "This Mac has no microphone that ClickWing can use."
            case .noSound: "The microphone gave no sound. Check which one is chosen in System Settings, under Sound."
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
            try await writing.waitForSound()
        } catch {
            microphone.close()
            await writing.cancel()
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

        /// A Bluetooth microphone takes a second or two to open.
        func waitForSound() async throws {
            for _ in 0..<250 where !gotSound.load(ordering: .relaxed) { try await Task.sleep(for: .milliseconds(20)) }
            if !gotSound.load(ordering: .relaxed) { throw Failed.noSound }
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

    /// The microphone, open from `init` to `close`. Not AVAudioEngine: that one goes silent when a
    /// Bluetooth microphone changes its rate on being opened.
    final class Microphone: NSObject, AVCaptureAudioDataOutputSampleBufferDelegate, @unchecked Sendable {
        private let session = AVCaptureSession()
        private let converter: Converter
        private let each: @Sendable (AnalyzerInput) -> Void

        init(format: AVAudioFormat, each: @escaping @Sendable (AnalyzerInput) -> Void) throws {
            (converter, self.each) = (Converter(to: format), each)
            super.init()
            let output = AVCaptureAudioDataOutput()
            output.setSampleBufferDelegate(self, queue: DispatchQueue(label: "ClickWing microphone"))
            guard let device = AVCaptureDevice.default(for: .audio) else { throw Failed.noMicrophone }
            let input = try AVCaptureDeviceInput(device: device)
            guard session.canAddInput(input), session.canAddOutput(output) else { throw Failed.noMicrophone }
            session.addInput(input)
            session.addOutput(output)
            session.startRunning()
        }

        func close() { session.stopRunning() }

        func captureOutput(_: AVCaptureOutput, didOutput sample: CMSampleBuffer, from _: AVCaptureConnection) {
            if let sound = Dictation.sound(sample).flatMap(converter.convert) { each(AnalyzerInput(buffer: sound)) }
        }
    }

    /// A microphone's sound, in its own format.
    static func sound(_ sample: CMSampleBuffer) -> AVAudioPCMBuffer? {
        let frames = AVAudioFrameCount(CMSampleBufferGetNumSamples(sample))
        guard frames > 0, let kind = sample.formatDescription,
            let sound = AVAudioPCMBuffer(pcmFormat: AVAudioFormat(cmAudioFormatDescription: kind), frameCapacity: frames)
        else { return nil }
        sound.frameLength = frames
        let status = CMSampleBufferCopyPCMDataIntoAudioBufferList(
            sample, at: 0, frameCount: Int32(frames), into: sound.mutableAudioBufferList)
        return status == noErr ? sound : nil
    }

    /// Sound in the form the speech model takes, whatever it comes in. Used by one thread at a time.
    final class Converter: @unchecked Sendable {
        private let format: AVAudioFormat
        private var converter: AVAudioConverter?

        init(to format: AVAudioFormat) { self.format = format }

        func convert(_ buffer: AVAudioPCMBuffer) -> AVAudioPCMBuffer? {
            if buffer.format == format { return buffer }
            // Another one when the microphone changes its format.
            if converter?.inputFormat != buffer.format {
                converter = AVAudioConverter(from: buffer.format, to: format)
                converter?.primeMethod = .none
            }
            let room = AVAudioFrameCount((Double(buffer.frameLength) * format.sampleRate / buffer.format.sampleRate).rounded(.up)) + 16
            guard let converter, let out = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: room) else { return nil }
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

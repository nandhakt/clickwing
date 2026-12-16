import AVFoundation
import Speech
import os
import Testing
@testable import ClickWing

private func hasSpeechModel() async -> Bool {
    guard let model = await Dictation.transcriber() else { return false }
    return await AssetInventory.status(forModules: [model]) == .installed
}

@MainActor @Suite
struct PushToTalkTests {
    /// A microphone that hears what a test says.
    private final class Mouth: @unchecked Sendable {
        var heard: @Sendable (String) -> Void = { _ in }
        var said = ""
        var fails = false
        var (opened, finished, cancelled) = (0, 0, 0)

        var open: PushToTalk.Open {
            { [self] heard in
                if fails { throw Dictation.Failed.noMicrophone }
                self.heard = heard
                opened += 1
                return .init(finish: { self.finished += 1; return self.said }, cancel: { self.cancelled += 1 })
            }
        }
    }

    private let ready = Access(accessibility: true, microphone: .allowed, speech: .ready)

    private func read(_ model: Model) -> String {
        spoken(RequestView(model: model)).map(\.text).joined(separator: "\n")
    }

    @Test func at05WhatWasSaidIsSentAndEscapeSendsNothing() async throws {
        let (core, mouth) = (FakeCore(), Mouth())
        nonisolated(unsafe) var turns = 0
        core.during = { turns += 1 }
        let model = Model(core: core, access: ready)
        let talk = PushToTalk(model: model, open: mouth.open)
        var escape: [Bool] = []
        talk.changed = { escape.append($0) }

        talk.press()
        talk.press()
        #expect(model.state == .listening && read(model).contains("One moment"))
        try await wait("the microphone") { model.microphoneOpen }
        #expect(mouth.opened == 1 && read(model).contains("Speak now"))
        mouth.heard("Open Text")
        try await wait("the words") { model.hearing == "Open Text" }
        #expect(read(model).contains("Open Text") && read(model).contains("Listening"))
        mouth.said = " Open TextEdit. "
        talk.release()
        try await wait("the turn") { turns == 1 && !model.working && model.hearing == nil }
        #expect(model.request == "Open TextEdit." && mouth.finished == 1 && mouth.cancelled == 0)

        mouth.said = "Delete everything"
        talk.press()
        try await wait("the microphone") { mouth.opened == 2 }
        talk.discard()
        #expect(model.hearing == nil, "it goes at once")
        talk.release()
        try await wait("the end") { escape.count == 4 }
        #expect(turns == 1 && model.request == "Open TextEdit." && mouth.finished == 1 && mouth.cancelled == 1)
        #expect(escape == [true, false, true, false])
    }

    @Test func escapeAfterTheReleaseStillDiscards() async throws {
        let model = Model(core: FakeCore(), access: ready)
        nonisolated(unsafe) var finishing = false
        let talk = PushToTalk(model: model) { _ in
            .init(finish: { finishing = true; try await Task.sleep(for: .milliseconds(100)); return "Delete everything" }, cancel: {})
        }
        var over = false
        talk.changed = { over = !$0 }
        talk.press()
        talk.release()
        try await wait("the release") { finishing }
        talk.discard()
        try await wait("the end") { over }
        #expect(model.request.isEmpty && !model.working)
    }

    @Test func stopAloneEndsTheTurnBeforeTheReleaseAndReachesNoModel() async throws {
        let (core, mouth) = (FakeCore(), Mouth())
        nonisolated(unsafe) var turns = 0
        core.during = { [unowned core] in
            turns += 1
            while core.stops.isEmpty { Thread.sleep(forTimeInterval: 0.01) }
        }
        let model = Model(core: core, access: ready)
        let talk = PushToTalk(model: model, open: mouth.open)
        var over = 0
        talk.changed = { if !$0 { over += 1 } }
        model.send("go")

        // Another request is not sent while this one runs.
        mouth.said = "Open Mail"
        talk.press()
        talk.release()
        try await wait("the end") { over == 1 }
        #expect(model.request == "go" && read(model).contains("still running") && core.stops.isEmpty)

        talk.press()
        try await wait("the microphone") { mouth.opened == 2 }
        mouth.heard("Stop.")
        try await wait("the stop") { core.stops == ["voice"] }
        try await wait("the end") { over == 2 }
        #expect(mouth.cancelled == 1)
        try await wait("the end of the turn") { !model.working }

        // With nothing to stop, the word is still not a request.
        mouth.said = "Cancel"
        talk.press()
        talk.release()
        try await wait("the end") { over == 3 }
        #expect(turns == 1 && core.stops == ["voice"] && model.request == "go")
        #expect(PushToTalk.isStop(" stop! ") && !PushToTalk.isStop("Stop the music") && !PushToTalk.isStop(""))
    }

    @Test func itSaysWhyNothingWasSentAndNeverListensForLong() async throws {
        func note(_ access: Access, _ mouth: Mouth = Mouth(), limit: Duration = .seconds(60), release: Bool = true) async throws -> (String, Mouth) {
            let model = Model(core: FakeCore(), access: access)
            let talk = PushToTalk(model: model, limit: limit, open: mouth.open)
            talk.press()
            if release { talk.release() }
            try await wait("the note") { model.notHeard != nil && model.hearing == nil }
            #expect(read(model).contains("Nothing was sent") && model.request.isEmpty)
            return (model.notHeard ?? "", mouth)
        }
        for access in [
            Access(accessibility: true), Access(accessibility: true, microphone: .denied, speech: .ready),
            Access(accessibility: true, microphone: .allowed, speech: .missing),
        ] {
            let (why, mouth) = try await note(access)
            #expect(why.contains("Privacy") && mouth.opened == 0, "\(why)")
        }
        #expect(try await note(ready).0.contains("heard nothing"))
        let broken = Mouth()
        broken.fails = true
        #expect(try await note(ready, broken).0.contains("no microphone"))
        let (why, mouth) = try await note(ready, limit: .milliseconds(50), release: false)
        #expect(why.contains("a minute") && mouth.cancelled == 1 && mouth.finished == 0)
    }

    /// Apple's model, on sound that the Mac speaks into memory. No microphone, and no file.
    @Test(.timeLimit(.minutes(1)), .enabled("needs Apple's speech model") { await hasSpeechModel() })
    func theSpeechModelWritesDownWhatIsSaid() async throws {
        let heard = OSAllocatedUnfairLock(initialState: [String]())
        let writing = try await Dictation.Writing { text in heard.withLock { $0.append(text) } }
        try await writing.start()
        let voice = AVSpeechSynthesizer()
        let sentence = AVSpeechUtterance(string: "Open the calendar and show me next week")
        sentence.voice = AVSpeechSynthesisVoice(language: "en-US")
        nonisolated(unsafe) var converter: Dictation.Converter?
        await withCheckedContinuation { done in
            nonisolated(unsafe) var over = false
            voice.write(sentence) { @Sendable buffer in
                guard let sound = buffer as? AVAudioPCMBuffer, !over else { return }
                if sound.frameLength == 0 {
                    over = true
                    return done.resume()
                }
                converter = converter ?? Dictation.Converter(from: sound.format, to: writing.format)
                if let sound = converter?.convert(sound) { writing.add(AnalyzerInput(buffer: sound)) }
            }
        }
        withExtendedLifetime(voice) {}
        let start = ContinuousClock.now
        let text = try await writing.finish()
        print("transcript ready \(ContinuousClock.now - start) after the last sound, \(heard.withLock { $0.count }) partial results")
        #expect(text.lowercased().contains("open the calendar") && text.lowercased().contains("next week"), "\(text)")
        #expect(heard.withLock { $0.last } == text)

    }

    /// A tap on the keys: the microphone gave nothing.
    @Test(.timeLimit(.minutes(1)), .enabled("needs Apple's speech model") { await hasSpeechModel() })
    func withoutASoundItStillEnds() async throws {
        let silent = try await Dictation.Writing { _ in }
        try await silent.start()
        #expect(try await silent.finish().isEmpty)
        // A hundredth of a second of silence.
        let short = try await Dictation.Writing { _ in }
        try await short.start()
        let hush = try #require(AVAudioPCMBuffer(pcmFormat: short.format, frameCapacity: 160))
        hush.frameLength = 160
        short.add(AnalyzerInput(buffer: hush))
        #expect(try await short.finish().isEmpty)
        let dropped = try await Dictation.Writing { _ in }
        try await dropped.start()
        await dropped.cancel()
    }
}

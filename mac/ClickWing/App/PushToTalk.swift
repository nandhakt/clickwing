import Foundation

/// Push-to-talk (spec: Speech): hold the shortcut to speak, release to send, Escape to discard.
/// What was said becomes a request like a typed one. Sound and text are in memory only.
@MainActor
final class PushToTalk {
    /// The open microphone.
    struct Ear: Sendable {
        /// Closes it, and gives all that was said.
        let finish: @Sendable () async throws -> String
        /// Closes it and forgets what was said.
        let cancel: @Sendable () async -> Void
    }

    typealias Open = @Sendable (_ heard: @escaping @Sendable (String) -> Void) async throws -> Ear

    private enum End { case released, discarded, tooLong }

    private let model: Model
    private let open: Open
    private let limit: Duration
    private var end: AsyncStream<End>.Continuation?
    private var discarded = false
    /// The keys came up before the microphone was open.
    private var early = false
    /// Listening begins, with true, or has ended. Escape is ClickWing's for just as long.
    var changed: (Bool) -> Void = { _ in }

    init(model: Model, limit: Duration = .seconds(60), open: @escaping Open = Dictation.open) {
        (self.model, self.limit, self.open) = (model, limit, open)
    }

    func press() {
        guard end == nil else { return }
        model.access.refresh()
        if let why = model.access.cannotListen { return model.didNotHear(why) }
        let (ends, end) = AsyncStream<End>.makeStream()
        (self.end, discarded, early) = (end, false, false)
        model.listen(true)
        changed(true)
        Task {
            await listen(until: ends)
            self.end = nil
            model.listen(false)
            changed(false)
        }
    }

    func release() {
        guard let end else { return }
        early = !model.microphoneOpen
        model.microphoneOpen = false
        // While the last words are being recognised.
        model.readAhead()
        end.yield(.released)
    }

    /// Also after the release, for as long as the request has not been sent.
    func discard() {
        guard let end else { return }
        discarded = true
        model.listen(false)
        end.yield(.discarded)
    }

    private func listen(until ends: AsyncStream<End>) async {
        do {
            let ear = try await open { [weak self] text in Task { @MainActor in self?.heard(text) } }
            model.microphoneOpen = !discarded && !early
            let timer = Task { [end, limit] in
                try await Task.sleep(for: limit)
                end?.yield(.tooLong)
            }
            defer { timer.cancel() }
            var how = End.discarded
            for await first in ends {
                how = first
                break
            }
            guard how == .released, !discarded else {
                await ear.cancel()
                if how == .tooLong { model.didNotHear("ClickWing stops listening after a minute. Nothing was sent.") }
                return
            }
            let text = try await ear.finish()
            if !discarded { said(text) }
        } catch {
            if !discarded { model.didNotHear(error.localizedDescription) }
        }
    }

    private func heard(_ text: String) {
        guard end != nil, !discarded else { return }
        // A stop does not wait for the release.
        if model.working, Self.isStop(text) {
            model.stop(.voice)
            discard()
        }
    }

    private func said(_ text: String) {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if Self.isStop(text) {
            model.stop(.voice)
        } else if text.isEmpty {
            model.didNotHear(
                early
                    ? "The microphone was not open yet. Hold \(model.settings.talk.label), wait for “Listening”, and then speak."
                    : "ClickWing heard no words. Hold \(model.settings.talk.label) while you speak.")
        } else if model.working {
            model.didNotHear("That was not sent, because a request is still running. Say “stop” to end it.")
        } else {
            model.send(text)
        }
    }

    /// The word alone: "stop the music" is a request.
    static func isStop(_ text: String) -> Bool {
        ["stop", "cancel"].contains(text.lowercased().trimmingCharacters(in: .letters.inverted))
    }
}

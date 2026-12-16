import SwiftUI
import Testing
@testable import ClickWing

@MainActor @Suite
struct LogoTests {
    private let ready = Access(accessibility: true, microphone: .allowed, speech: .ready)

    private func says(_ model: Model) -> String { model.sign?.word ?? "" }

    /// The panel comes only with something to read or to decide, and the box goes when the request is sent.
    @Test func onlyAnAnswerAQuestionOrATroubleOpensACard() async throws {
        let core = FakeCore()
        let model = Model(core: core, access: ready)
        let panel = RequestPanel(model: model) {}
        panel.alphaValue = 0
        defer { panel.close() }
        var cards = 0
        model.needsPerson = { _ in cards += 1 }

        // Instant: no card.
        core.answer = Answer(text: "No model was used.", isError: false, fast: true, model: "")
        panel.open()
        #expect(panel.isVisible && model.typing)
        model.send("scroll down")
        #expect(!model.typing && says(model) == "Working" && model.sign?.line == "“scroll down”")
        try await wait("the box to go") { !panel.isVisible }
        try await wait("the end") { !model.working }
        #expect(says(model) == "Done" && cards == 0)

        // The model's answer, which may say that it failed, is always shown.
        core.answer = Answer(text: "I could not find the note.", isError: false, fast: false, model: "m")
        model.send("read my note")
        try await wait("the end") { !model.working }
        #expect(says(model) == "Done" && cards == 1 && model.hasCard)

        // A failure.
        core.answer = Answer(text: "The app did not do it.", isError: true, fast: true, model: "")
        model.send("click Save")
        try await wait("the end") { !model.working }
        #expect(model.sign == nil && cards == 2)
        panel.close()
        #expect(model.problem == nil && model.request.isEmpty, "a closed card is gone")

        // The person stopped it, and knows.
        core.during = { [unowned core] in while core.stops.isEmpty { Thread.sleep(forTimeInterval: 0.01) } }
        model.send("go")
        model.stop(.panel)
        #expect(says(model) == "Stopping")
        try await wait("the end") { !model.working }
        #expect(says(model) == "Stopped" && cards == 2)
    }

    @Test func theLogoIsThereWhileItListensAndGoesAfter() async throws {
        let model = Model(core: FakeCore(), access: ready)
        var stops = 0
        let logo = FloatingLogo(model: model, open: {}) { stops += 1 }
        #expect(!logo.panel.isVisible)
        model.listen(true)
        try await wait("the logo") { logo.panel.isVisible }
        #expect(!logo.panel.canBecomeKey && logo.panel.level > .statusBar && !logo.panel.ignoresMouseEvents)
        #expect(says(model) == "One moment")
        model.microphoneOpen = true
        #expect(says(model) == "Listening")
        model.listen(false)
        try await wait("the end") { !logo.panel.isVisible }
        #expect(stops == 0)
    }
}

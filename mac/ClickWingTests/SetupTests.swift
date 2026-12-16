import AppKit
import Testing
@testable import ClickWing

@MainActor @Suite
struct SetupTests {
    private func read(_ model: Model, _ step: SetupStep) -> [(role: NSAccessibility.Role?, text: String)] {
        spoken(SetupView(model: model, step: step))
    }

    @Test func thePaneIsNamedAsThisMacOSNamesIt() {
        #expect(Access.pane(onMacOS: 26) == "Accessibility")
        #expect(Access.pane(onMacOS: 27) == "Device Control and Data Access" && Access.pane(onMacOS: 30) == Access.pane(onMacOS: 27))
    }

    @Test func everyStepCanBeReadAndUsedByVoiceOver() {
        let controls: Set<NSAccessibility.Role> = [.button, .textField, .checkBox, .radioButton, .popUpButton]
        for (i, step) in SetupStep.allCases.enumerated() {
            for access in [Access(accessibility: false), Access(accessibility: true, microphone: .allowed, speech: .ready)] {
                let found = read(Model(core: FakeCore(), access: access), step)
                #expect(found.contains { $0.text.contains(step.title) } && found.contains { $0.text.contains("Step \(i + 1) of 3") })
                let nameless = found.filter { ($0.role.map(controls.contains) ?? false) && $0.text.isEmpty }
                #expect(nameless.isEmpty, "\(step)")
            }
        }
    }

    @Test func itAsksForAccessibilityAndTheMicrophoneAndNothingElse() {
        let model = Model(core: FakeCore(), access: Access(accessibility: false))
        let words = SetupStep.allCases.flatMap { read(model, $0) }.map(\.text).joined(separator: "\n")
        #expect(words.contains(Access.pane) && words.contains("Microphone"))
        #expect(!words.contains("Input Monitoring") && !words.contains("Screen Recording"), "\(words)")
        #expect(words.contains("if you would rather type"))
        let usage = Bundle.main.infoDictionary?.keys.filter { $0.hasSuffix("UsageDescription") }
        #expect(usage == ["NSMicrophoneUsageDescription"])
    }

    @Test func withoutThePermissionARequestSaysSoAndNothingRuns() {
        let core = FakeCore()
        nonisolated(unsafe) var ran = false
        core.during = { ran = true }
        let model = Model(core: core, access: Access(accessibility: false))
        model.send("open Mail")
        #expect(!model.working && !ran && model.problem?.contains(Access.pane) == true)
        let panel = spoken(RequestView(model: model)).map(\.text)
        #expect(panel.contains { $0.contains("Open System Settings") }, "\(panel)")
        #expect(model.cannotPractise?.contains(Access.pane) == true)
    }

    @Test func practiceRunsInDryRunAndGivesTheModeBack() async throws {
        let core = FakeCore()
        nonisolated(unsafe) var mode: Mode?
        core.during = { [unowned core] in mode = core.saved.mode }
        let model = Model(core: core)
        var opened = 0
        model.openPractice = { opened += 1 }
        model.practise()
        #expect(opened == 0 && model.cannotPractise != nil, "the engine is not known to be ready")
        await model.checkEngine()
        model.practise()
        #expect(model.practised && model.request == Model.practiceRequest)
        try await wait("the end") { !model.working }
        #expect(opened == 1 && mode == .dryRun && model.settings.mode == .background && core.saved.mode == .background)
        // A request of the person's own is not the practice run.
        model.send("open Mail")
        #expect(!model.practised)
        try await wait("the end") { !model.working }
        #expect(mode == .background)
    }
}

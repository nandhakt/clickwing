import AppKit
import Carbon.HIToolbox
import Testing
@testable import ClickWing

@MainActor @Suite
struct ModelTests {
    @Test func thePanelNamesTheModelThatAnsweredNotTheOneAskedFor() async throws {
        let core = FakeCore()
        core.saved.models = ["claude": "sonnet"]
        core.answer = Answer(text: "Done: hello", isError: false, fast: false, model: "model-that-answered")
        let model = Model(core: core)
        model.send("  say hello ")
        #expect(model.state == .working && model.request == "say hello")
        try await wait("the answer") { !model.working }
        let read = spoken(RequestView(model: model)).map(\.text).joined(separator: "\n")
        #expect(read.contains("Answered by") && read.contains("model-that-answered"), "\(read)")
        #expect(read.contains("Done: hello") && read.contains("AI"), "\(read)")
    }

    @Test func anInstantCommandIsDoneWithoutACard() async throws {
        let core = FakeCore()
        core.answer = Answer(text: "No model was used.", isError: false, fast: true, model: "")
        let model = Model(core: core)
        model.readAhead()
        try await wait("the window") { core.readsAhead == 1 }
        model.send("click Save")
        model.progress("Clicked Save")
        model.readAhead() // not during a turn
        try await wait("the end") { !model.working }
        #expect(!model.hasCard && core.readsAhead == 1)
        let read = spoken(LogoView(model: model)).map(\.text).joined(separator: "\n")
        #expect(read.contains("Done") && read.contains("Clicked Save") && !read.contains("AI"), "\(read)")
    }

    @Test func aTurnThatEndsInAnErrorShowsClickWingsWordsAndNoAnswer() async throws {
        let core = FakeCore()
        core.answer = Answer(text: "Stopped after 40 actions", isError: true, fast: false, model: "m")
        let model = Model(core: core)
        model.send("go on for ever")
        try await wait("the end") { !model.working }
        #expect(model.answer == nil && model.problem == "Stopped after 40 actions")
    }

    @Test func at18ThePersonIsToldAndEveryChangeSigned() {
        let core = FakeCore()
        core.refused = true
        let model = Model(core: core)
        model.typing = true
        for view in [spoken(RequestView(model: model)), spoken(SettingsView(model: model, place: SettingsPlace()))] {
            #expect(view.contains { $0.text.contains("Your settings were reset") })
        }
        model.change { _ in } // "Keep defaults"
        #expect(!model.settingsRefused)

        // A change that cannot be saved is not used, and the person is told.
        core.saveFails = true
        model.change { $0.cautionRule = false }
        #expect(model.settings.cautionRule && model.saveProblem == "no Keychain")
    }

    @Test func aQuestionWaitsForThePersonAndStopDismissesIt() async throws {
        let core = FakeCore()
        let shell = SystemShell()
        nonisolated(unsafe) var answers: [String?] = []
        core.during = { answers.append(shell.ask(question: "Which file?", choices: ["a", "b"])) }
        let model = Model(core: core)
        shell.model = model
        var shown = 0
        model.needsPerson = { _ in shown += 1 }

        model.send("open it")
        try await wait("the question") { model.question != nil }
        #expect(model.state == .waiting && shown == 1)
        let read = spoken(RequestView(model: model)).map(\.text).joined(separator: "\n")
        #expect(read.contains("AI") && read.contains("Which file?"), "\(read)")
        model.reply("b")
        try await wait("the end") { !model.working }

        model.send("open it")
        try await wait("the question") { model.question != nil }
        model.stop(.menu)
        try await wait("the end") { !model.working }
        #expect(answers == ["b", nil] && core.stops == ["menu"])
    }

    @Test func everyControlHasSomethingToRead() {
        let core = FakeCore()
        core.saved.localModels = true
        core.saved.allowed = [AppEntry(name: "TextEdit", bundleId: "com.apple.TextEdit", teamId: "Apple")]
        let model = Model(core: core)
        let controls: Set<NSAccessibility.Role> = [.button, .textField, .checkBox, .radioButton, .popUpButton]
        model.typing = true
        var views = [spoken(RequestView(model: model))]
        model.listen(true)
        views.append(spoken(LogoView(model: model)))
        model.listen(false)
        for section in SettingsSection.allCases {
            let place = SettingsPlace()
            place.section = section
            views.append(spoken(SettingsView(model: model, place: place)))
        }
        for what in [Asking.What.consent(app: "Finder", bundleId: "com.apple.finder"), .forward(app: "Safari")] {
            views.append(spoken(TrustedView(what: what, status: .init(ready: true), provider: "Anthropic", local: false)))
        }
        for (i, view) in views.enumerated() {
            let found = view.filter { $0.role.map(controls.contains) ?? false }
            #expect(!found.isEmpty, "view \(i)")
            let nameless = found.enumerated().filter { $0.element.text.isEmpty }
            #expect(nameless.isEmpty, "view \(i): \(nameless)")
        }
    }

    @Test func theMenuSaysTheStateAndHoldsEveryItem() {
        let model = Model(core: FakeCore())
        let items = MenuBar.items(model)
        let titles = items.map(\.title)
        #expect(titles.first == "Ready" && titles.contains("Development build"))
        for title in ["Stop", "Background", "Dry-run", "Engine", "Allowed apps…", "Settings…", "Quit ClickWing"] {
            #expect(titles.contains(title))
        }
        #expect(items.first { $0.title == "Stop" }?.isEnabled == false)
        let engines = items.first { $0.title == "Engine" }?.submenu?.items.map(\.title) ?? []
        #expect(!engines.contains("Ollama"), "local models are off by default")
    }

    @Test func aShortcutNeedsAModifierAndReadsAsItsKeys() {
        #expect(defaultSettings().shortcut.label == "Option + Shift + Space")
        func press(_ flags: NSEvent.ModifierFlags) -> Shortcut? {
            NSEvent.keyEvent(
                with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: 0, context: nil,
                characters: "\r", charactersIgnoringModifiers: "\r", isARepeat: false, keyCode: UInt16(kVK_Return))
                .flatMap { Shortcut($0) }
        }
        #expect(press([]) == nil && press(.shift) == nil)
        #expect(press([.command, .shift])?.label == "Shift + Command + Return")
    }

    @Test func anAppIsWhoItsSignatureSays() throws {
        #expect(Identity.named("Finder").map { [$0.bundleId, $0.teamId] } == ["com.apple.finder", "Apple"])
        let textEdit = Identity.app(at: URL(filePath: "/System/Applications/TextEdit.app"))
        #expect(textEdit == AppEntry(name: "TextEdit", bundleId: "com.apple.TextEdit", teamId: "Apple"))
        #expect(Identity.named("../Applications/TextEdit") == nil && Identity.named("No such app") == nil)

        // A copy that says it is TextEdit but is signed by nobody.
        let fake = FileManager.default.temporaryDirectory.appending(path: "clickwing-\(getpid())/TextEdit.app")
        let contents = fake.appending(path: "Contents/MacOS")
        try FileManager.default.createDirectory(at: contents, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: fake.deletingLastPathComponent()) }
        let plist = ["CFBundleIdentifier": "com.apple.TextEdit", "CFBundleExecutable": "TextEdit"]
        try PropertyListEncoder().encode(plist).write(to: fake.appending(path: "Contents/Info.plist"))
        try Data("#!/bin/sh\n".utf8).write(to: contents.appending(path: "TextEdit"))
        #expect(Identity.app(at: fake) == nil)
    }
}

import SwiftUI
import Testing
@testable import ClickWing

/// Writes a light and a dark picture of every panel and settings section, for the review that
/// DESIGN.md section 8 asks for. Runs only when told where: `make screenshots`.
@MainActor
@Suite(.enabled(if: ProcessInfo.processInfo.environment["CLICKWING_SHOTS"] != nil))
struct Screenshots {
    let folder = URL(filePath: ProcessInfo.processInfo.environment["CLICKWING_SHOTS"] ?? "")

    private func shoot(_ name: String, _ view: some View) async throws {
        for dark in [false, true] {
            let file = folder.appending(path: "\(name)-\(dark ? "dark" : "light").png")
            try #require(picture(view, dark: dark).representation(using: .png, properties: [:])).write(to: file)
        }
    }

    private func model(_ change: (FakeCore) -> Void = { _ in }) -> Model {
        let core = FakeCore()
        change(core)
        return Model(core: core)
    }

    @Test func panel() async throws {
        let empty = Model(core: FakeCore(), access: Access(accessibility: true, microphone: .allowed, speech: .ready))
        empty.typing = true
        try await shoot("panel-1-box", RequestView(model: empty))

        let working = model { $0.during = { Thread.sleep(forTimeInterval: 3) } }
        working.send("Open TextEdit and type hello")
        for line in ["Opened TextEdit", "Reading TextEdit", "Typed in First Text View"] { working.progress(line) }
        try await shoot("panel-2-working", RequestView(model: working))

        let done = model { $0.answer = Answer(text: "TextEdit is open and “hello” is typed.", isError: false, fast: false, model: "claude-sonnet-5-5") }
        done.send("Open TextEdit and type hello")
        for line in ["Opened TextEdit", "Reading TextEdit", "Typed in First Text View"] { done.progress(line) }
        try await wait("the answer") { !done.working }
        try await shoot("panel-3-answer", RequestView(model: done))

        let asking = model { $0.during = { Thread.sleep(forTimeInterval: 3) } }
        asking.send("Rename the report")
        asking.progress("Reading Finder")
        asking.ask(.init(text: "There are two reports. Which one?", choices: ["Report May", "Report June"], reply: Reply<String?>()))
        try await shoot("panel-4-question", RequestView(model: asking))

        let failed = model {
            $0.saved.mode = .dryRun
            $0.saved.localModels = true
            $0.saved.engine = .ollama
            $0.saved.models = ["ollama": "a-local-model"]
            $0.answer = Answer(text: "Stopped after 120 seconds without anything from you.", isError: true, fast: false, model: "")
        }
        failed.send("Sort my notes")
        try await wait("the end") { !failed.working }
        try await shoot("panel-5-stopped", RequestView(model: failed))

        let paused = model { $0.during = { Thread.sleep(forTimeInterval: 5) } }
        paused.send("Fill in the form")
        for line in ["Reading Notes", "Clicked New note"] { paused.progress(line) }
        paused.pause("You switched to Mail. ClickWing leaves you there, and waits before its next step.")
        try await shoot("panel-7-paused", RequestView(model: paused))
        paused.escapeIsGone(because: "ClickWing cannot see you press Escape, because Accessibility is off for it. It goes on by itself once you turn it on.")
        try await shoot("panel-8-no-escape", RequestView(model: paused))

        let unasked = model()
        unasked.didNotHear(unasked.access.cannotListen ?? "")
        try await shoot("panel-9-no-microphone", RequestView(model: unasked))

        let reset = model { $0.refused = true }
        reset.typing = true
        try await shoot("panel-6-settings-reset", RequestView(model: reset))
    }

    /// The floating logo, through a spoken request.
    @Test func logo() async throws {
        func shot(_ name: String, _ model: Model) async throws {
            try await shoot("logo-\(name)", LogoView(model: model).background(RK.color.bgTrack))
        }
        let ready = Access(accessibility: true, microphone: .allowed, speech: .ready)
        let core = FakeCore()
        core.answer = Answer(text: "No model was used.", isError: false, fast: true, model: "")
        core.during = { Thread.sleep(forTimeInterval: 4) }
        let model = Model(core: core, access: ready)
        model.listen(true)
        try await shot("1-one-moment", model)
        model.microphoneOpen = true
        try await shot("2-listening", model)
        model.listen(false)
        model.send("Scroll down")
        try await shot("3-working", model)
        model.progress("Scrolled down in Safari")
        model.pause("You switched to Mail.")
        try await shot("4-paused", model)
        model.resume()
        for _ in 0..<500 where model.working { try await Task.sleep(for: .milliseconds(10)) }
        try await shot("5-done", model)
        model.didNotHear("ClickWing heard no words. Hold \(model.settings.talk.label) while you speak.")
        try await shot("6-nothing-sent", model)
    }

    /// The overlay over a stand-in for an app's window. The real one never appears in a picture
    /// of the screen.
    @Test func overlay() async throws {
        let screen = CGRect(x: 0, y: 0, width: 900, height: 560)
        let frame = CGRect(x: 130, y: 110, width: 640, height: 400)
        func element(_ x: Double, _ y: Double, _ width: Double, _ height: Double) -> Place {
            .screen(area: Area(x: frame.minX + x, y: frame.minY + y, width: width, height: height))
        }
        func shot(_ name: String, _ draw: (Overlay) -> Void) async throws {
            let overlay = Overlay { _ in frame }
            overlay.begin()
            overlay.work(in: "Notes", window: 1)
            draw(overlay)
            try await shoot("overlay-\(name)", ZStack(alignment: .topLeading) {
                RK.color.bgTrack
                StandIn().frame(width: frame.width, height: frame.height).offset(x: frame.minX, y: frame.minY)
                OverlayView(overlay: overlay, screen: screen)
            }.frame(width: screen.width, height: screen.height))
        }
        try await shot("1-working") { _ in }
        try await shot("2-dry-run") {
            $0.target(CGRect(x: frame.minX + 24, y: frame.minY + 68, width: 592, height: 40), in: 1)
            $0.target(CGRect(x: frame.minX + 557, y: frame.minY + 344, width: 59, height: 32), in: 1)
            $0.end()
        }
        try await shot("3-model") {
            $0.add([
                Shape(kind: .outline, window: 1, place: element(24, 68, 592, 40), text: "The title goes here", items: []),
                Shape(kind: .arrow, window: 1, place: element(557, 344, 59, 32), text: "Then press Save", items: []),
                Shape(kind: .label, window: 1, place: .window(area: Area(x: 0.04, y: 0.31, width: 0, height: 0)), text: "Write the note in this box", items: []),
                Shape(kind: .checklist, window: 1, place: element(24, 190, 0, 0), text: "To do", items: ["Give it a title", "Write the note", "Save it"]),
            ])
        }
    }

    /// Every step of setup, before and after what it asks for.
    @Test func setup() async throws {
        func shot(_ name: String, _ step: SetupStep, _ access: Access = Access(accessibility: true), _ change: (FakeCore) -> Void = { _ in }) async throws {
            let core = FakeCore()
            change(core)
            let model = Model(core: core, access: access)
            await model.checkEngine()
            try await shoot("setup-\(name)", SetupView(model: model, step: step))
        }
        try await shot("1-allow-off", .allow, Access(accessibility: false))
        try await shot("1-allow-downloading", .allow, Access(accessibility: true, microphone: .allowed, speech: .downloading(0.4)))
        try await shot("1-allow-denied", .allow, Access(accessibility: true, microphone: .denied, speech: .missing))
        try await shot("1-allow-on", .allow, Access(accessibility: true, microphone: .allowed, speech: .ready))
        try await shot("2-engine", .engine)
        try await shot("2-engine-missing", .engine) { $0.state = .notInstalled }
        try await shot("2-engine-other", .engine) { $0.saved.engine = .anthropic }
        try await shot("3-practice", .practice)
        try await shot("3-practice-not-ready", .practice) { $0.state = .notInstalled }

        let core = FakeCore()
        core.answer = Answer(text: "In a real run I would have typed “hello” in TextEdit.", isError: false, fast: false, model: "claude-sonnet-5-5")
        let model = Model(core: core)
        await model.checkEngine()
        model.practise()
        for line in ["Reading TextEdit", "Would type in First Text View"] { model.progress(line) }
        try await wait("the answer") { !model.working }
        try await shoot("setup-3-practice-done", SetupView(model: model, step: .practice))
    }

    /// The consent, bring-forward and confirmation panels, settled.
    @Test func trusted() async throws {
        func shot(_ name: String, _ what: Asking.What, ignored: Bool = false) async throws {
            let status = TrustedPanel.Status(ready: true, left: { if case .confirm = what { 24 } else { nil } }(), ignored: ignored)
            try await shoot("trusted-\(name)", TrustedView(what: what, status: status, provider: "Anthropic", local: false))
        }
        func confirm(_ sentence: String, _ detail: String? = nil, _ reason: String? = nil) -> Asking.What {
            .confirm(Confirmation(sentence: sentence, detail: detail, reason: reason, window: nil, target: nil))
        }
        try await shot("1-consent", .consent(app: "TextEdit", bundleId: "com.apple.TextEdit"))
        try await shot("2-forward", .forward(app: "Safari"))
        try await shot("3-confirm", confirm("Click button Send in Mail, window Re: Q4 invoice", nil, "The reply is written and addressed to Maya."))
        try await shot("4-confirm-text", confirm("Type this in text field Message in Slack, window Design", "The Q4 invoice is paid.\nThanks for waiting!", "You asked me to tell the team."))
        try await shot("5-confirm-terminal", confirm("Press return in Terminal, window build. It runs this line", "% rm -rf build"))
        try await shot("6-confirm-long", confirm("Type this in text area in TextEdit, window Untitled", Array(repeating: "A long text can be scrolled, so all of it can be read before it is typed.", count: 14).joined(separator: "\n")))
        try await shot("7-ignored", confirm("Click button Delete All in Notes, window Notes"), ignored: true)
    }

    @Test func settings() async throws {
        let apps = [
            AppEntry(name: "TextEdit", bundleId: "com.apple.TextEdit", teamId: "Apple"),
            AppEntry(name: "Notes", bundleId: "com.apple.Notes", teamId: "Apple"),
        ]
        func show(_ name: String, _ section: SettingsSection, _ change: (FakeCore) -> Void = { _ in }) async throws {
            let place = SettingsPlace()
            place.section = section
            try await shoot("settings-\(name)", SettingsView(model: model(change), place: place))
        }
        try await show("1-engine", .engine)
        try await show("2-engine-local", .engine) {
            $0.saved.localModels = true
            $0.saved.engine = .ollama
            $0.state = .notInstalled
        }
        try await show("3-shortcuts", .shortcuts)
        try await show("3-shortcuts-clash", .shortcuts) {
            $0.saved.shortcut = Shortcut(key: 49, modifiers: 0x1000 | 0x0800)
            $0.saved.talk = Shortcut(key: 49, modifiers: 0x0100)
        }
        try await show("4-allowed-empty", .allowed)
        try await show("5-allowed", .allowed) { $0.saved.allowed = apps }
        try await show("6-protected", .protected)
        try await show("7-privacy", .privacy)
        try await show("8-updates", .updates)
        // The engine's details are below the fold: each alone, at full height.
        for (name, engine, key) in [("9-details-claude", EngineId.claudeCode, false), ("10-details-key", .anthropic, false),
            ("11-details-saved-key", .compatible, true), ("12-details-ollama", .ollama, false)] {
            let m = model {
                $0.saved.engine = engine
                $0.saved.localModels = true
                $0.state = engine == .anthropic ? .notSignedIn : .ready
                if key { $0.keys = [engine] }
            }
            await m.checkEngine()
            try await shoot("settings-\(name)", Card { EngineDetails(model: m) }
                .padding(RK.space.s16).frame(width: Metrics.panelWidth).background(RK.color.bg))
        }
    }
}

/// Any app's window, with a field and a button.
private struct StandIn: View {
    var body: some View {
        VStack(alignment: .trailing, spacing: RK.space.s16) {
            Text("New note").type(RK.type.sectionHeading).foregroundStyle(RK.color.title).frame(maxWidth: .infinity, alignment: .leading)
            TextBox(label: "Title", text: .constant(""), placeholder: "Title")
            Spacer()
            Button("Save") {}.buttonStyle(.rkSecondary)
        }
        .padding(RK.space.s24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .surface(RK.color.bg, border: RK.color.lineStrong, radius: RK.radius.card)
    }
}

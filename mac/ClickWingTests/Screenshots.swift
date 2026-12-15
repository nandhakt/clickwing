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
            let window = window(view, dark: dark)
            try await Task.sleep(for: .milliseconds(300))
            guard let host = window.contentView else { return }
            window.setContentSize(host.fittingSize)
            host.layoutSubtreeIfNeeded()
            let picture = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
            host.cacheDisplay(in: host.bounds, to: picture)
            let file = folder.appending(path: "\(name)-\(dark ? "dark" : "light").png")
            try #require(picture.representation(using: .png, properties: [:])).write(to: file)
        }
    }

    private func model(_ change: (FakeCore) -> Void = { _ in }) -> Model {
        let core = FakeCore()
        change(core)
        return Model(core: core)
    }

    @Test func panel() async throws {
        try await shoot("panel-1-empty", RequestView(model: model()))

        let working = model { $0.during = { Thread.sleep(forTimeInterval: 3) } }
        working.send("Open TextEdit and type hello")
        for line in ["Opened TextEdit", "Reading TextEdit", "Typed in First Text View"] { working.progress(line) }
        try await shoot("panel-2-working", RequestView(model: working))

        let done = model { $0.answer = Answer(text: "TextEdit is open and “hello” is typed.", isError: false, model: "claude-sonnet-5-5") }
        done.send("Open TextEdit and type hello")
        for line in ["Opened TextEdit", "Reading TextEdit", "Typed in First Text View"] { done.progress(line) }
        try await wait("the answer") { !done.working }
        try await shoot("panel-3-answer", RequestView(model: done))

        let asking = model { $0.during = { Thread.sleep(forTimeInterval: 3) } }
        asking.send("Rename the report")
        asking.progress("Reading Finder")
        asking.ask(.init(text: "There are two reports. Which one?", choices: ["Report May", "Report June"], reply: Reply()))
        try await shoot("panel-4-question", RequestView(model: asking))

        let failed = model {
            $0.saved.mode = .dryRun
            $0.saved.localModels = true
            $0.saved.engine = .ollama
            $0.saved.models = ["ollama": "a-local-model"]
            $0.answer = Answer(text: "Stopped after 120 seconds without anything from you.", isError: true, model: "")
        }
        failed.send("Sort my notes")
        try await wait("the end") { !failed.working }
        try await shoot("panel-5-stopped", RequestView(model: failed))

        try await shoot("panel-6-settings-reset", RequestView(model: model { $0.refused = true }))
    }

    @Test func settings() async throws {
        let apps = [
            AppEntry(name: "TextEdit", bundleId: "com.apple.TextEdit", teamId: "Apple"),
            AppEntry(name: "Notes", bundleId: "com.apple.Notes", teamId: "Apple"),
        ]
        func show(_ name: String, _ section: SettingsSection, _ change: (FakeCore) -> Void = { _ in }) async throws {
            let place = Place()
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

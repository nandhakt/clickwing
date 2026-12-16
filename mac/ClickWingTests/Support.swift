import SwiftUI
import Testing
@testable import ClickWing

/// A core that answers as told and does nothing.
final class FakeCore: CoreProtocol, @unchecked Sendable {
    var saved = defaultSettings()
    var refused = false
    var saveFails = false
    var answer = Answer(text: "", isError: false, fast: false, model: "")
    var state = EngineState.ready
    var keys: Set<EngineId> = []
    /// Runs during the turn, on its thread.
    var during: @Sendable () -> Void = {}
    var stops: [String] = []
    var inputs: [Input] = []

    func settings() -> AppSettings { saved }
    func settingsRefused() -> Bool { refused }
    func saveSettings(settings: AppSettings) throws {
        if saveFails { throw CoreError.Failed(reason: "no Keychain") }
        saved = settings
    }
    func engineState(engine _: EngineId) -> EngineState { state }
    func hasKey(engine: EngineId) -> Bool { keys.contains(engine) }
    func storeKey(engine: EngineId, key: String) throws { if key.isEmpty { keys.remove(engine) } else { keys.insert(engine) } }
    func clearLogs() throws {}
    func runTurn(text _: String) throws -> Answer {
        during()
        return answer
    }
    var answers: [String] = []
    func logAnswer(panel: String, button: String, source: String, pid: Int32?, bundleId: String?, outcome: String) {
        answers.append("\(panel) \(button) \(source)\(pid.map { " \($0)" } ?? "")\(bundleId.map { " \($0)" } ?? "") \(outcome)")
    }
    func stop(by: String) { stops.append(by) }
    func personInput(input: Input) { inputs.append(input) }
    var readsAhead = 0
    func readAhead() { readsAhead += 1 }
    func rest() {}
    func shutDown() {}
}

/// A window that draws as the one in use does.
private final class FrontWindow: NSWindow {
    override var isKeyWindow: Bool { true }
    override var isMainWindow: Bool { true }
}

/// A view in a window that is never shown.
@MainActor
func window(_ view: some View, dark: Bool = false) -> NSWindow {
    let host = NSHostingView(rootView: view)
    let window = FrontWindow(contentRect: .zero, styleMask: .borderless, backing: .buffered, defer: false)
    window.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
    window.isReleasedWhenClosed = false
    window.contentView = host
    window.setContentSize(host.fittingSize)
    host.layoutSubtreeIfNeeded()
    return window
}

/// What a view draws.
@MainActor
func picture(_ view: some View, dark: Bool = false) throws -> NSBitmapImageRep {
    let window = window(view, dark: dark)
    RunLoop.main.run(until: .now + 0.3)
    let host = try #require(window.contentView)
    window.setContentSize(host.fittingSize)
    host.layoutSubtreeIfNeeded()
    let picture = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
    host.cacheDisplay(in: host.bounds, to: picture)
    return picture
}

/// What VoiceOver is given: every element under a view, with its role and what is read.
@MainActor
func spoken(_ view: some View) -> [(role: NSAccessibility.Role?, text: String)] {
    var found: [(NSAccessibility.Role?, String)] = []
    // SwiftUI's own elements answer these calls without declaring the protocol.
    func walk(_ element: AnyObject) {
        let label: String?? = element.accessibilityLabel?()
        let title: String?? = element.accessibilityTitle?()
        let value: Any?? = element.accessibilityValue?()
        let role: NSAccessibility.Role?? = element.accessibilityRole?()
        if role == .scrollBar { return } // AppKit's own
        let parts = [label ?? nil, title ?? nil, (value ?? nil) as? String]
        found.append((role ?? nil, parts.compactMap(\.self).filter { !$0.isEmpty }.joined(separator: " ")))
        let children: [Any]?? = element.accessibilityChildren?()
        for child in (children ?? nil) ?? [] { walk(child as AnyObject) }
    }
    // SwiftUI makes this tree only once something asks for it from outside, as VoiceOver does.
    let me = AXUIElementCreateApplication(getpid())
    AXUIElementSetAttributeValue(me, "AXEnhancedUserInterface" as CFString, kCFBooleanTrue)
    let window = window(view)
    RunLoop.main.run(until: .now + 0.05)
    if let content = window.contentView { walk(content) }
    return found
}

@MainActor
func wait(_ what: String, until done: () -> Bool) async throws {
    for _ in 0..<200 where !done() { try await Task.sleep(for: .milliseconds(10)) }
    struct Late: Error { let what: String }
    if !done() { throw Late(what: what) }
}

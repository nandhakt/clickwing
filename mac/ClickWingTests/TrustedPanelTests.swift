import AppKit
import Carbon.HIToolbox
import Testing
@testable import ClickWing

/// Off the screen and never given the keyboard, so a test run does not get in the way of whoever
/// is using the Mac. Everything else is the panel's own.
private final class UnseenPanel: TrustedPanel {
    override var isKeyWindow: Bool { true }
    override func makeKeyAndOrderFront(_: Any?) {
        setFrameOrigin(NSPoint(x: -20_000, y: -20_000))
        orderFrontRegardless()
    }
}

/// The trusted panel's input. The events are handed to the panel here, inside the test, and never
/// posted to the system: source process 0 is what macOS gives real input.
@MainActor @Suite(.serialized)
struct TrustedPanelTests {
    private let core = FakeCore()
    private let shell = SystemShell()

    private static func key(_ code: Int, _ flags: CGEventFlags = [], from source: Int64 = 0) -> NSEvent {
        let event = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(code), keyDown: true)!
        event.flags = flags
        event.setIntegerValueField(.eventSourceUnixProcessID, value: source)
        return NSEvent(cgEvent: event)!
    }

    /// A press and release of the mouse on a button, found by what VoiceOver reads.
    private func click(_ name: String, in panel: TrustedPanel, from source: Int64 = 0) throws {
        let found = try #require(button(name, in: panel))
        let place: CGRect = try #require(found.accessibilityFrame?())
        let frame = panel.convertFromScreen(place)
        for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            let plain = try #require(NSEvent.mouseEvent(
                with: type, location: CGPoint(x: frame.midX, y: frame.midY), modifierFlags: [],
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: panel.windowNumber, context: nil,
                eventNumber: 0, clickCount: 1, pressure: 1))
            let event = try #require(plain.cgEvent)
            event.setIntegerValueField(.eventSourceUnixProcessID, value: source)
            let made = try #require(NSEvent(cgEvent: event))
            panel.sendEvent(made)
        }
    }

    private func button(_ name: String, in panel: TrustedPanel) -> AnyObject? {
        let me = AXUIElementCreateApplication(getpid())
        AXUIElementSetAttributeValue(me, "AXEnhancedUserInterface" as CFString, kCFBooleanTrue)
        RunLoop.main.run(until: .now + 0.05)
        func find(_ element: AnyObject) -> AnyObject? {
            let (role, label): (NSAccessibility.Role??, String??) = (element.accessibilityRole?(), element.accessibilityLabel?())
            if role == .button, label == name { return element }
            let children: [Any]?? = element.accessibilityChildren?()
            return ((children ?? nil) ?? []).lazy.compactMap { find($0 as AnyObject) }.first
        }
        return panel.contentView.flatMap(find)
    }

    /// Asks one question on a turn's thread, has `answer` deal with the panel, and gives back what
    /// the turn was told.
    private func ask<T: Sendable>(
        _ question: @escaping @Sendable (SystemShell) -> T, _ answer: (TrustedPanel, Model) async throws -> Void
    ) async throws -> T? {
        nonisolated(unsafe) var told: T?
        let shell = shell
        core.during = { told = question(shell) }
        let model = Model(core: core, overlay: Overlay { _ in CGRect(x: 0, y: 0, width: 400, height: 300) })
        shell.model = model
        let panel = UnseenPanel(model: model)
        model.send("go")
        try await wait("the panel") { panel.isVisible }
        #expect(model.state == .waiting)
        try await answer(panel, model)
        try await wait("the end") { !model.working }
        #expect(!panel.isVisible && model.overlay.asked == nil)
        return told
    }

    private nonisolated static let send = Confirmation(
        sentence: "Click button Send in Mail, window Re: Q4 invoice", detail: nil, reason: "The reply is ready", window: 1,
        target: Area(x: 10, y: 10, width: 50, height: 20))

    private nonisolated static let confirm: @Sendable (SystemShell) -> Bool = { $0.confirm(about: send) }

    @Test func commandReturnAndAClickConfirmOnceThePanelHasSettled() async throws {
        let told1 = try await ask(Self.confirm) { panel, model in
            #expect(model.overlay.asked != nil, "the target is outlined")
            _ = panel.performKeyEquivalent(with: Self.key(kVK_Return, .maskCommand))
            #expect(model.asking != nil, "too soon: that key was meant for something else")
            try await wait("settling") { panel.status.ready }
            panel.sendEvent(Self.key(kVK_Return))
            panel.sendEvent(Self.key(kVK_Space))
            #expect(model.asking != nil, "only Command + Return")
            _ = panel.performKeyEquivalent(with: Self.key(kVK_Return, .maskCommand))
        }
        #expect(told1 == true)
        let told2 = try await ask(Self.confirm) { panel, _ in
            try await wait("settling") { panel.status.ready }
            try click("Do it", in: panel)
        }
        #expect(told2 == true)
        #expect(core.answers == ["confirm do_it hardware 0 too_soon"] + Array(repeating: "confirm do_it hardware 0 answered", count: 2))
    }

    @Test func escapeAndCancelDeclineAtOnce() async throws {
        #expect(try await ask(Self.confirm) { panel, _ in panel.sendEvent(Self.key(kVK_Escape)) } == false)
        #expect(try await ask(Self.confirm) { panel, _ in try click("Cancel", in: panel) } == false)
        #expect(try await ask(Self.confirm) { _, model in model.stop(.menu) } == false)
        #expect(core.answers == ["hardware 0", "hardware 0", "stop"].map { "confirm cancel \($0) answered" })
    }

    /// AT-08, as far as it goes without posting an event: what another program posts carries its
    /// process ID, and an accessibility press carries no event at all.
    @Test func at08WhatAnotherProgramDoesAnswersNothing() async throws {
        let told3 = try await ask(Self.confirm) { panel, model in
            try await wait("settling") { panel.status.ready }
            #expect(!panel.status.ignored)
            _ = panel.performKeyEquivalent(with: Self.key(kVK_Return, .maskCommand, from: 4242))
            panel.sendEvent(Self.key(kVK_Escape, from: 4242))
            try click("Do it", in: panel, from: 4242)
            try click("Cancel", in: panel, from: 4242)
            #expect(model.asking != nil && panel.status.ignored)
            let doIt = try #require(button("Do it", in: panel))
            _ = doIt.accessibilityPerformPress?()
            try await Task.sleep(for: .milliseconds(100))
            #expect(model.asking != nil, "pressed through the accessibility API")
            // Who tried is on record, by process and bundle ID, and how often, up to a limit.
            #expect(core.answers == ["do_it", "cancel", "do_it", "cancel"].map { "confirm \($0) process 4242 refused" }
                + ["confirm do_it accessibility refused"])
            panel.sendEvent(Self.key(kVK_Escape, from: Int64(getpid())))
            #expect(core.answers.last == "confirm cancel process \(getpid()) \(Bundle.main.bundleIdentifier!) refused")
            for _ in 0..<200 { panel.sendEvent(Self.key(kVK_Escape, from: 4242)) }
            #expect(core.answers.count == 100)
            panel.sendEvent(Self.key(kVK_Escape))
            #expect(core.answers.last == "confirm cancel hardware 0 answered")
        }
        #expect(told3 == false)
    }

    @Test func consentIsForTheSessionOrKeptInTheSettings() async throws {
        let consent: @Sendable (SystemShell) -> Consent = {
            $0.consent(app: "Finder", bundleId: "com.apple.finder", teamId: "Apple")
        }
        func answer(_ name: String) async throws -> Consent? {
            try await ask(consent) { panel, _ in
                try await wait("settling") { panel.status.ready }
                try click(name, in: panel)
            }
        }
        #expect(try await answer("Not now") == .notNow)
        #expect(core.answers == ["consent not_now hardware 0 answered"])
        #expect(try await answer("This session") == .session)
        #expect(core.saved.allowed.isEmpty)
        #expect(try await answer("Always") == .always)
        #expect(core.saved.allowed == [AppEntry(name: "Finder", bundleId: "com.apple.finder", teamId: "Apple")])
        (core.saved, core.saveFails) = (defaultSettings(), true)
        #expect(try await answer("Always") == .session, "it could not be kept")
    }

    @Test func bringingForwardIsAskedInTheSpecsWords() async throws {
        let told4 = try await ask({ $0.allowForward(app: "finder") }) { panel, _ in
            #expect(panel.title == "ClickWing needs to bring Finder to the front to type here. Allow for this turn?")
            try await wait("settling") { panel.status.ready }
            try click("Allow", in: panel)
        }
        #expect(told4 == true)
    }

    /// AT-07's timer. Consent has none.
    @Test func at07AConfirmationCancelsItselfAfterThirtySeconds() async throws {
        let told5 = try await ask(Self.confirm) { panel, model in
            #expect(panel.patience == 30 && panel.status.left == 30)
            panel.patience = 1
            try await wait("it cancels itself") { model.asking == nil }
        }
        #expect(core.answers == ["confirm cancel timer answered"])
        #expect(told5 == false)
        let told6 = try await ask({ $0.allowForward(app: "Finder") }) { panel, model in
            panel.patience = 0
            try await wait("settling") { panel.status.ready }
            #expect(model.asking != nil && panel.status.left == nil)
            panel.sendEvent(Self.key(kVK_Escape))
        }
        #expect(told6 == false)
    }

    @Test func thePanelKeepsClearOfItsTargetAndAboveEverythingOfClickWings() {
        let area = CGRect(x: 0, y: 0, width: 1400, height: 900)
        let size = CGSize(width: 480, height: 220)
        for x in stride(from: 0, to: 1400, by: 50) {
            for y in stride(from: 0, to: 900, by: 50) {
                let target = CGRect(x: x, y: y, width: 120, height: 32)
                let frame = CGRect(origin: TrustedPanel.origin(for: size, in: area, avoiding: target), size: size)
                #expect(!frame.intersects(target) && area.contains(frame), "\(target)")
            }
        }
        let model = Model(core: core)
        #expect(TrustedPanel(model: model).level > RequestPanel(model: model) {}.level)
    }
}

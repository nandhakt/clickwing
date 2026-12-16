import Carbon.HIToolbox
import Testing
@testable import ClickWing

@MainActor @Suite
struct KillSwitchTests {
    private static func key(_ code: Int, _ flags: CGEventFlags = [], from pid: Int64 = 0, held: Bool = false) -> CGEvent {
        let event = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(code), keyDown: true)!
        event.flags = flags
        // Never posted, so macOS does not write the real one over this.
        event.setIntegerValueField(.eventSourceUnixProcessID, value: pid)
        event.setIntegerValueField(.keyboardEventAutorepeat, value: held ? 1 : 0)
        return event
    }

    @Test func escapeTwiceWithinASecondFromTheRealKeyboardStops() {
        let start = ContinuousClock.now
        func stops(_ presses: [(CGEvent, after: Double)]) -> [String] {
            let core = FakeCore()
            let ears = Ears(core: core) {}
            for (event, after) in presses { ears.hear(.keyDown, event, at: start + .seconds(after)) }
            return core.stops
        }
        let escape = Self.key(kVK_Escape)
        #expect(stops([(escape, 0), (escape, 1)]) == ["escape"])
        #expect(stops([(escape, 0), (escape, 0.2), (escape, 0.4)]) == ["escape"])
        #expect(stops([(escape, 0)]).isEmpty)
        #expect(stops([(escape, 0), (escape, 1.1)]).isEmpty)
        #expect(stops([(escape, 0), (Self.key(kVK_ANSI_A), 0.1), (escape, 0.2)]).isEmpty)
        #expect(stops([(escape, 0), (Self.key(kVK_Escape, held: true), 0.5)]).isEmpty)
        #expect(stops([(escape, 0), (Self.key(kVK_Escape, .maskCommand), 0.2)]).isEmpty)
        #expect(stops([(escape, 0), (Self.key(kVK_Escape, from: 42), 0.2)]).isEmpty, "another program's")
    }

    @Test func thePersonsInputIsToldApartFromAProgramsAndWhatSwitchesAppIsSeen() {
        let core = FakeCore()
        let ears = Ears(core: core) {}
        ears.hear(.keyDown, Self.key(kVK_Tab, .maskCommand))
        ears.hear(.keyDown, Self.key(kVK_RightArrow, [.maskControl, .maskSecondaryFn, .maskNumericPad]))
        ears.hear(.keyDown, Self.key(kVK_Tab))
        ears.hear(.keyDown, Self.key(kVK_RightArrow, .maskCommand))
        func mouse(_ type: CGEventType, from pid: Int64 = 0) {
            let at = CGPoint(x: 5, y: 7)
            let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: at, mouseButton: .left)!
            event.setIntegerValueField(.eventSourceUnixProcessID, value: pid)
            ears.hear(type, event)
        }
        mouse(.leftMouseDown)
        mouse(.mouseMoved)
        mouse(.leftMouseDown, from: 42)
        mouse(.mouseMoved, from: 42)
        #expect(core.inputs == [.switch, .switch, .key, .key, .click, .move(x: 5, y: 7)])
    }

    @Test func at15WithoutTheTapTheTurnPausesWithinASecondAndGoesOnWhenItIsBack() async throws {
        let core = FakeCore()
        core.during = { Thread.sleep(forTimeInterval: 1) }
        let model = Model(core: core)
        var (allowed, alive, closed) = (true, true, 0)
        let guarding = KillSwitch(model: model) {
            allowed ? .init(alive: { alive }, close: { closed += 1 }) : nil
        }
        var told = 0
        model.gotPaused = { _ in told += 1 }
        model.turnChanged = { if model.working { guarding.begin() } else { guarding.end() } }
        model.send("go")
        let start = ContinuousClock.now
        #expect(model.paused == nil && model.overlay.pill == .working)
        (allowed, alive) = (false, false)
        guarding.check(at: start)
        guarding.check(at: start + .seconds(0.9))
        #expect(model.paused == nil, "macOS may give it back at once")
        guarding.check(at: start + .seconds(1))
        guarding.check(at: start + .seconds(2))
        #expect(model.state == .paused && model.overlay.pill == .noEscape && told == 1)
        let read = spoken(RequestView(model: model)).map(\.text).joined(separator: "\n")
        #expect(read.contains("you press Escape") && !read.contains("Continue"), "\(read)")
        (allowed, alive) = (true, true)
        guarding.check(at: start + .seconds(3))
        #expect(model.state == .working && model.overlay.pill == .working)
        try await wait("the end") { !model.working }
        #expect(closed == 2, "the dead one, and the last at the end of the turn")

        // No tap when the turn starts: paused before the first step.
        allowed = false
        model.send("go")
        #expect(model.state == .paused)
        try await wait("the end") { !model.working }
        #expect(model.noEscape == nil)
    }

    @Test func aPausedTurnWaitsForContinueOrStop() async throws {
        let core = FakeCore()
        let shell = SystemShell()
        nonisolated(unsafe) var waited: [Bool] = []
        core.during = {
            waited.append(shell.hold())
            shell.pause(why: "You switched to Notes.")
            waited.append(shell.hold())
        }
        let model = Model(core: core)
        shell.model = model
        for end in [{ model.resume() }, { model.stop(.hotkey) }] {
            waited = []
            model.send("go")
            try await wait("the pause") { model.state == .paused }
            try await Task.sleep(for: .milliseconds(50))
            #expect(waited == [false] && model.overlay.pill == .paused)
            let read = spoken(RequestView(model: model)).map(\.text).joined(separator: "\n")
            #expect(read.contains("You switched to Notes.") && read.contains("Continue"), "\(read)")
            #expect(MenuBar.items(model).first?.title == "Paused")
            end()
            try await wait("the end") { !model.working }
            #expect(waited == [false, true] && model.paused == nil)
        }
        #expect(core.stops == ["hotkey"])
    }
}

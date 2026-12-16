import AppKit
import Carbon.HIToolbox
import SwiftUI
import Testing
@testable import ClickWing

@MainActor @Suite
struct ShortcutTests {
    private let defaults = defaultSettings()

    @Test func theDefaultsAreFreeInMacOS() {
        #expect(defaults.talk.isAlone && defaults.talk.label == "Right Option" && defaults.talk.held == UInt32(optionKey))
        #expect(defaults.shortcut.label == "Option + Shift + Space")
        let all = SystemShortcuts.enabled()
        #expect(all.count > 20, "macOS gave its list")
        #expect(SystemShortcuts.clash(with: defaults.shortcut, on: all) == nil && SystemShortcuts.clash(with: defaults.talk, on: all) == nil)
        #expect(SystemShortcuts.clash(with: .stop, on: all) == nil)
    }

    @Test func aClashIsNamed() {
        func space(_ modifiers: Int) -> Shortcut { Shortcut(key: UInt32(kVK_Space), modifiers: UInt32(modifiers)) }
        #expect(SystemShortcuts.clash(with: space(controlKey), on: []) == .init(name: "Select the previous input source", isOn: false))
        let next = SystemShortcuts.clash(with: space(controlKey | optionKey), on: [space(controlKey | optionKey)])
        #expect(next == .init(name: "Select next source in Input menu", isOn: true))
        #expect(SystemShortcuts.clash(with: space(controlKey | shiftKey), on: []) == nil, "off, and stays off")
        #expect(SystemShortcuts.clash(with: space(controlKey | shiftKey), on: [space(controlKey | shiftKey)])?.name == "Show/Hide Trackpad Handwriting")
        let unnamed = Shortcut(key: UInt32(kVK_ANSI_K), modifiers: UInt32(cmdKey))
        #expect(SystemShortcuts.clash(with: unnamed, on: [unnamed]) == .init(name: nil, isOn: true))

        let model = Model(core: FakeCore())
        func read(_ shortcut: Shortcut, on: [Shortcut]) -> String {
            spoken(ShortcutCard(model: model, title: "Panel", help: "", shortcut: shortcut, usual: shortcut, other: (.stop, ""), isTaken: false, onThisMac: on) { _ in })
                .map(\.text).joined(separator: "\n")
        }
        let warned = read(space(controlKey | optionKey), on: [])
        #expect(warned.contains("“Select next source in Input menu”") && warned.contains("off on this Mac") && warned.contains("Change"), "\(warned)")
        #expect(!read(defaults.shortcut, on: []).contains("macOS uses"))
    }

    @Test func theUsualShortcutIsOnePressAwayAndInWords() {
        #expect(defaults.shortcut.label == "Option + Shift + Space" && defaults.talk.label == "Right Option")
        let core = FakeCore()
        core.saved.talk = Shortcut(key: UInt32(kVK_Space), modifiers: UInt32(controlKey | shiftKey))
        let model = Model(core: core)
        func read() -> String { spoken(VStack { ShortcutsSection(model: model) }).map(\.text).joined(separator: "\n") }
        #expect(read().contains("Use Right Option") && !read().contains("Use Option + Shift + Space"), "\(read())")
        model.change { $0.talk = defaults.talk }
        #expect(!read().contains("Use Right Option"))
    }

    @Test func aKeyOnTheLeftIsRefusedWithAReason() {
        func event(_ type: NSEvent.EventType, _ key: Int, _ flags: UInt) -> NSEvent {
            NSEvent.keyEvent(
                with: type, location: .zero, modifierFlags: .init(rawValue: flags), timestamp: 0, windowNumber: 0, context: nil,
                characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: UInt16(key))!
        }
        let (option, shift) = (NSEvent.ModifierFlags.option.rawValue, NSEvent.ModifierFlags.shift.rawValue)
        func last(_ events: [NSEvent], canBeAlone: Bool = true) -> ShortcutChoice.Heard? {
            var choice = ShortcutChoice(canBeAlone: canBeAlone)
            return events.map { choice.hear($0) }.last
        }
        let up = event(.flagsChanged, kVK_Option, 0)
        let left = event(.flagsChanged, kVK_Option, option | 0x20)
        #expect(last([left, up]) == .onTheLeft)
        #expect(last([left, up], canBeAlone: false) == .nothing)
        #expect(last([event(.flagsChanged, kVK_RightOption, option | 0x40), up]) == .chosen(defaults.talk))
        // On the way to a combination, and after it, the left key is fine.
        let both = event(.flagsChanged, kVK_Shift, option | shift)
        #expect(last([left, both, up]) == .nothing)
        #expect(last([left, both, event(.keyDown, kVK_Space, option | shift)]) == .chosen(defaults.shortcut))
        #expect(last([left, both, event(.keyDown, kVK_Space, option | shift), up]) == .nothing)
        #expect(last([event(.keyDown, kVK_Escape, 0)]) == .cancelled)
    }

    @Test func oneKeyOnTheRightCanBeChosen() {
        func press(_ key: Int, _ flags: UInt) -> Shortcut? {
            NSEvent.keyEvent(
                with: .flagsChanged, location: .zero, modifierFlags: .init(rawValue: flags), timestamp: 0, windowNumber: 0, context: nil,
                characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: UInt16(key)
            ).flatMap { Shortcut(aloneIn: $0) }
        }
        let option = NSEvent.ModifierFlags.option.rawValue
        #expect(press(kVK_RightOption, option | 0x40) == defaults.talk)
        #expect(press(kVK_RightOption, 0) == nil, "it comes up")
        #expect(press(kVK_Option, option | 0x20) == nil, "the left one")
        #expect(press(kVK_RightOption, option | 0x40 | NSEvent.ModifierFlags.shift.rawValue) == nil)
    }

    // MARK: Holding right Option

    private static let option = CGEventFlags(rawValue: CGEventFlags.maskAlternate.rawValue | 0x40)

    /// A keyboard, and what came of what it did.
    @MainActor private final class Keyboard {
        var said: [String] = []
        var open: [[CGEventType]] = []
        private(set) var key: HeldKey!

        init(patience: Duration = .milliseconds(20)) {
            key = HeldKey(
                patience: patience,
                open: { [unowned self] kinds, _ in
                    open.append(kinds)
                    return .init(alive: { true }, close: { self.open.removeAll { $0 == kinds } })
                },
                down: { [unowned self] in said.append("down") }, pressed: { [unowned self] in said.append("pressed") },
                released: { [unowned self] in said.append("released") }, spoiled: { [unowned self] in said.append("spoiled") })
            key.use(Shortcut(key: UInt32(kVK_RightOption), modifiers: 0))
        }

        func option(_ down: Bool, _ more: CGEventFlags = [], pid: Int64 = 0) {
            key.hear(.init(type: .flagsChanged, code: UInt32(kVK_RightOption), flags: down ? ShortcutTests.option.union(more) : more, pid: pid))
        }
    }

    @Test func holdingItIsPressedAndLettingGoIsReleased() async throws {
        let keyboard = Keyboard()
        #expect(keyboard.open == [[.flagsChanged]], "nothing that is typed is seen between uses")
        keyboard.option(true)
        #expect(keyboard.said == ["down"] && keyboard.open.count == 2)
        try await wait("the press") { keyboard.said.count == 2 }
        keyboard.option(false)
        #expect(keyboard.said == ["down", "pressed", "released"] && keyboard.open.count == 1)
        keyboard.key.use(nil)
        #expect(keyboard.open.isEmpty)
    }

    @Test func anythingElseMeansItWasNotForSpeaking() async throws {
        let e = HeldKey.Stroke(type: .keyDown, code: UInt32(kVK_ANSI_E), flags: Self.option)
        // Typing é, and a short tap: too quick for the microphone to open.
        let quick = Keyboard()
        quick.option(true)
        quick.key.hear(e)
        quick.option(false)
        quick.option(true)
        quick.option(false)
        // With another modifier, from another program, or the left key.
        quick.option(true, .maskCommand)
        quick.option(true, pid: 42)
        quick.key.hear(.init(type: .flagsChanged, code: UInt32(kVK_Option), flags: CGEventFlags(rawValue: CGEventFlags.maskAlternate.rawValue | 0x20)))
        try await Task.sleep(for: .milliseconds(60))
        #expect(quick.said == ["down", "down"])

        for other in [e, .init(type: .leftMouseDown, flags: Self.option), .init(type: .flagsChanged, code: UInt32(kVK_Shift), flags: Self.option.union(.maskShift))] {
            let keyboard = Keyboard()
            keyboard.option(true)
            try await wait("the press") { keyboard.said.count == 2 }
            keyboard.key.hear(.init(type: .keyDown, code: UInt32(kVK_ANSI_E), pid: 42)) // the driver's own typing
            #expect(keyboard.said.count == 2)
            keyboard.key.hear(other)
            keyboard.option(false)
            #expect(keyboard.said == ["down", "pressed", "spoiled"] && keyboard.open.count == 1)
        }
    }
}

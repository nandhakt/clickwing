import AppKit
import Carbon.HIToolbox

/// A key with Carbon modifier flags, as the settings hold it.
struct Shortcut: Equatable {
    var key: UInt32
    var modifiers: UInt32

    private static let marks: [(NSEvent.ModifierFlags, Int, String)] = [
        (.control, controlKey, "Control"), (.option, optionKey, "Option"), (.shift, shiftKey, "Shift"), (.command, cmdKey, "Command"),
    ]

    /// Stops a turn without the event tap. Fixed: it has to be the same when it is needed.
    static let stop = Shortcut(key: UInt32(kVK_Escape), modifiers: UInt32(controlKey | optionKey))

    init(key: UInt32, modifiers: UInt32) { (self.key, self.modifiers) = (key, modifiers) }

    /// Nil unless it has Control, Option or Command: a plain key would be lost to every app.
    init?(_ event: NSEvent) {
        let held = Self.marks.filter { event.modifierFlags.contains($0.0) }
        guard held.contains(where: { $0.0 != .shift }) else { return nil }
        self.init(key: UInt32(event.keyCode), modifiers: held.reduce(0) { $0 | UInt32($1.1) })
    }

    /// A modifier key on the right that can be held alone: its own mark in an event's flags,
    /// the flag it shares with the left one, what Carbon calls that, and its name. The left ones are in too many other shortcuts.
    static let alone: [UInt32: (mark: UInt64, flag: CGEventFlags, carbon: UInt32, name: String)] = [
        UInt32(kVK_RightOption): (0x40, .maskAlternate, UInt32(optionKey), "Right Option"),
        UInt32(kVK_RightCommand): (0x10, .maskCommand, UInt32(cmdKey), "Right Command"),
        UInt32(kVK_RightControl): (0x2000, .maskControl, UInt32(controlKey), "Right Control"),
    ]

    /// Nil unless the event is one of those keys going down, with no other modifier.
    init?(aloneIn event: NSEvent) {
        let key = UInt32(event.keyCode)
        guard let one = Self.alone[key], UInt64(event.modifierFlags.rawValue) & one.mark != 0,
            Self.marks.filter({ event.modifierFlags.contains($0.0) }).map({ UInt32($0.1) }) == [one.carbon]
        else { return nil }
        self.init(key: key, modifiers: 0)
    }

    var isAlone: Bool { modifiers == 0 && Self.alone[key] != nil }

    /// The modifiers that are down while it is held.
    var held: UInt32 { isAlone ? Self.alone[key]?.carbon ?? 0 : modifiers }

    /// In words: not everyone knows the signs for the keys.
    var label: String {
        if isAlone, let name = Self.alone[key]?.name { return name }
        return (Self.marks.filter { modifiers & UInt32($0.1) != 0 }.map(\.2) + [keyName]).joined(separator: " + ")
    }

    private var keyName: String {
        let named = [
            kVK_Space: "Space", kVK_Return: "Return", kVK_Tab: "Tab", kVK_Escape: "Escape", kVK_Delete: "Delete",
            kVK_LeftArrow: "Left Arrow", kVK_RightArrow: "Right Arrow", kVK_UpArrow: "Up Arrow", kVK_DownArrow: "Down Arrow",
        ]
        if let name = named[Int(key)] { return name }
        // The letter this key types on the keyboard in use.
        guard let source = TISCopyCurrentASCIICapableKeyboardLayoutInputSource()?.takeRetainedValue(),
            let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData)
        else { return "Key \(key)" }
        let layout = Unmanaged<CFData>.fromOpaque(data).takeUnretainedValue() as Data
        var (dead, length, text) = (UInt32(0), 0, [UniChar](repeating: 0, count: 4))
        let status = layout.withUnsafeBytes {
            UCKeyTranslate(
                $0.bindMemory(to: UCKeyboardLayout.self).baseAddress, UInt16(key), UInt16(kUCKeyActionDisplay), 0,
                UInt32(LMGetKbdType()), OptionBits(kUCKeyTranslateNoDeadKeysMask), &dead, text.count, &length, &text)
        }
        let name = String(utf16CodeUnits: text, count: length).uppercased()
        return status == noErr && !name.trimmingCharacters(in: .controlCharacters).isEmpty ? name : "Key \(key)"
    }
}

/// Finds the shortcut a person presses after Change.
struct ShortcutChoice {
    enum Heard: Equatable { case nothing, cancelled, chosen(Shortcut), onTheLeft }

    /// One modifier key on the right will do.
    let canBeAlone: Bool
    private var alone: Shortcut?
    private var left = false

    init(canBeAlone: Bool) { self.canBeAlone = canBeAlone }

    /// A modifier key alone counts once it comes up again with nothing pressed in between.
    mutating func hear(_ event: NSEvent) -> Heard {
        guard event.type == .flagsChanged else {
            (alone, left) = (nil, false)
            if let new = Shortcut(event) { return .chosen(new) }
            return event.keyCode == kVK_Escape ? .cancelled : .nothing
        }
        let down = event.modifierFlags.intersection([.option, .command, .control, .shift])
        if down.isEmpty {
            defer { (alone, left) = (nil, false) }
            return alone.map(Heard.chosen) ?? (left ? .onTheLeft : .nothing)
        }
        guard canBeAlone else { return .nothing }
        let wasUp = alone == nil && !left
        alone = Shortcut(aloneIn: event)
        left = wasUp && [kVK_Option, kVK_Command, kVK_Control].contains(Int(event.keyCode)) && down.rawValue.nonzeroBitCount == 1
        return .nothing
    }
}

/// A shortcut registered with macOS: it works in every app and needs no permission.
@MainActor
final class HotKey {
    private var registered: EventHotKeyRef?
    private let id: UInt32
    private let pressed: () -> Void
    private let released: () -> Void

    init(_ id: UInt32, released: @escaping () -> Void = {}, _ pressed: @escaping () -> Void) {
        (self.id, self.pressed, self.released) = (id, pressed, released)
        let kinds = [kEventHotKeyPressed, kEventHotKeyReleased].map {
            EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32($0))
        }
        // Kept for as long as the app runs, so the pointer to it stays good.
        InstallEventHandler(
            GetApplicationEventTarget(),
            { _, event, me in
                guard let me else { return noErr }
                // Every HotKey hears of every one. The wrong one passes it on.
                var which = EventHotKeyID()
                GetEventParameter(
                    event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID), nil,
                    MemoryLayout<EventHotKeyID>.size, nil, &which)
                let key = Unmanaged<HotKey>.fromOpaque(me).takeUnretainedValue()
                let down = GetEventKind(event) == UInt32(kEventHotKeyPressed)
                return MainActor.assumeIsolated {
                    guard which.id == key.id else { return OSStatus(eventNotHandledErr) }
                    down ? key.pressed() : key.released()
                    return noErr
                }
            }, kinds.count, kinds, Unmanaged.passRetained(self).toOpaque(), nil)
    }

    /// False when another app has it.
    func register(_ shortcut: Shortcut) -> Bool {
        unregister()
        let id = EventHotKeyID(signature: 0, id: id)
        return RegisterEventHotKey(
            shortcut.key, shortcut.modifiers, id, GetApplicationEventTarget(), 0, &registered) == noErr
    }

    func unregister() {
        if let registered { UnregisterEventHotKey(registered) }
        registered = nil
    }
}

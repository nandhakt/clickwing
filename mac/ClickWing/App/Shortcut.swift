import AppKit
import Carbon.HIToolbox

/// A key with Carbon modifier flags, as the settings hold it.
struct Shortcut: Equatable {
    var key: UInt32
    var modifiers: UInt32

    private static let marks: [(NSEvent.ModifierFlags, Int, String)] = [
        (.control, controlKey, "⌃"), (.option, optionKey, "⌥"), (.shift, shiftKey, "⇧"), (.command, cmdKey, "⌘"),
    ]

    init(key: UInt32, modifiers: UInt32) { (self.key, self.modifiers) = (key, modifiers) }

    /// Nil unless it has Control, Option or Command: a plain key would be lost to every app.
    init?(_ event: NSEvent) {
        let held = Self.marks.filter { event.modifierFlags.contains($0.0) }
        guard held.contains(where: { $0.0 != .shift }) else { return nil }
        self.init(key: UInt32(event.keyCode), modifiers: held.reduce(0) { $0 | UInt32($1.1) })
    }

    var label: String {
        Self.marks.filter { modifiers & UInt32($0.1) != 0 }.map(\.2).joined(separator: " ") + " " + keyName
    }

    private var keyName: String {
        let named = [
            kVK_Space: "Space", kVK_Return: "↩", kVK_Tab: "⇥", kVK_Escape: "⎋", kVK_Delete: "⌫",
            kVK_LeftArrow: "←", kVK_RightArrow: "→", kVK_UpArrow: "↑", kVK_DownArrow: "↓",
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

/// The request panel's shortcut, registered with macOS: it works in every app and needs no
/// permission.
@MainActor
final class HotKey {
    private var registered: EventHotKeyRef?
    private let pressed: () -> Void

    init(_ pressed: @escaping () -> Void) {
        self.pressed = pressed
        var kind = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        // Kept for as long as the app runs, so the pointer to it stays good.
        InstallEventHandler(
            GetApplicationEventTarget(),
            { _, _, me in
                guard let me else { return noErr }
                let key = Unmanaged<HotKey>.fromOpaque(me).takeUnretainedValue()
                MainActor.assumeIsolated { key.pressed() }
                return noErr
            }, 1, &kind, Unmanaged.passRetained(self).toOpaque(), nil)
    }

    /// False when another app has it.
    func register(_ shortcut: Shortcut) -> Bool {
        if let registered { UnregisterEventHotKey(registered) }
        registered = nil
        let id = EventHotKeyID(signature: OSType(bitPattern: Int32(0)), id: 1)
        return RegisterEventHotKey(
            shortcut.key, shortcut.modifiers, id, GetApplicationEventTarget(), 0, &registered) == noErr
    }
}

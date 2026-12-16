import Carbon.HIToolbox

/// The shortcuts of macOS itself, as System Settings has them now.
enum SystemShortcuts {
    struct Clash: Equatable {
        /// What macOS calls it; nil when it is on but not one of the names below.
        let name: String?
        let isOn: Bool
    }

    private static let (control, option, shift, command) = (controlKey, optionKey, shiftKey, cmdKey)

    /// The names in System Settings, under Keyboard, for the keys macOS gives them.
    private static let names: [(Int, Int, String)] = [
        (kVK_Space, control, "Select the previous input source"),
        (kVK_Space, control | option, "Select next source in Input menu"),
        (kVK_Space, control | shift, "Show/Hide Trackpad Handwriting"),
        (kVK_Space, control | command, "Emoji & Symbols"),
        (kVK_Space, command, "Show Spotlight search"),
        (kVK_Space, option | command, "Show Finder search window"),
        (kVK_UpArrow, control, "Mission Control"),
        (kVK_DownArrow, control, "Application windows"),
        (kVK_LeftArrow, control, "Move left a space"),
        (kVK_RightArrow, control, "Move right a space"),
        (kVK_Tab, command, "the app switcher"),
        (kVK_Escape, option | command, "Force Quit"),
        (kVK_ANSI_Grave, command, "Move focus to next window"),
        (kVK_ANSI_D, option | command, "Turn Dock hiding on/off"),
        (kVK_ANSI_3, shift | command, "Save picture of screen as a file"),
        (kVK_ANSI_3, control | shift | command, "Copy picture of screen to the clipboard"),
        (kVK_ANSI_4, shift | command, "Save picture of selected area as a file"),
        (kVK_ANSI_4, control | shift | command, "Copy picture of selected area to the clipboard"),
        (kVK_ANSI_5, shift | command, "Screenshot and recording options"),
        (kVK_ANSI_Slash, shift | command, "Show Help menu"),
        (kVK_F5, command, "Turn VoiceOver on or off"),
    ]

    /// These come on by themselves with a second input source, so they count while they are off.
    private static let inputSources = [control, control | option]

    /// Keys whose events carry the fn mark although nobody holds fn.
    private static let fnKeys: Set<Int> = [
        kVK_UpArrow, kVK_DownArrow, kVK_LeftArrow, kVK_RightArrow, kVK_F1, kVK_F2, kVK_F3, kVK_F4, kVK_F5, kVK_F6, kVK_F7,
        kVK_F8, kVK_F9, kVK_F10, kVK_F11, kVK_F12,
    ]

    static func clash(with shortcut: Shortcut, on: [Shortcut] = enabled()) -> Clash? {
        let isOn = on.contains(shortcut)
        let input = Int(shortcut.key) == kVK_Space && inputSources.contains(Int(shortcut.modifiers))
        guard isOn || input else { return nil }
        let name = names.first { $0.0 == Int(shortcut.key) && $0.1 == Int(shortcut.modifiers) }?.2
        return Clash(name: name, isOn: isOn)
    }

    static func enabled() -> [Shortcut] {
        var list: Unmanaged<CFArray>?
        guard CopySymbolicHotKeys(&list) == noErr, let all = list?.takeRetainedValue() as? [[String: Any]] else { return [] }
        return all.compactMap { one in
            guard one[kHISymbolicHotKeyEnabled] as? Bool == true, let key = one[kHISymbolicHotKeyCode] as? Int,
                let modifiers = one[kHISymbolicHotKeyModifiers] as? Int, key < 0xffff
            else { return nil }
            let fn = Int(kEventKeyModifierFnMask)
            return Shortcut(key: UInt32(key), modifiers: UInt32(fnKeys.contains(key) ? modifiers & ~fn : modifiers))
        }
    }
}

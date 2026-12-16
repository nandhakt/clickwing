import AppKit

/// The menu bar icon and its native menu (DESIGN.md, section 6). The state is said in the menu
/// until its badges are designed.
@MainActor
final class MenuBar: NSObject, NSMenuDelegate {
    private let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
    private let model: Model
    private let openPanel: () -> Void
    private let openSettings: (SettingsSection) -> Void
    private let openSetup: () -> Void

    init(
        model: Model, openPanel: @escaping () -> Void, openSettings: @escaping (SettingsSection) -> Void,
        openSetup: @escaping () -> Void
    ) {
        (self.model, self.openPanel, self.openSettings, self.openSetup) = (model, openPanel, openSettings, openSetup)
        super.init()
        let icon = NSImage(named: "Logo/menubar")
        icon?.size = NSSize(width: RK.component.menuBarIcon, height: RK.component.menuBarIcon)
        icon?.isTemplate = true
        item.button?.image = icon
        item.button?.setAccessibilityLabel("ClickWing")
        let menu = NSMenu()
        menu.delegate = self
        menu.autoenablesItems = false
        item.menu = menu
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        for item in Self.items(model) { menu.addItem(item) }
        for item in menu.items where item.action != nil { item.target = self }
        menu.items.compactMap(\.submenu).flatMap(\.items).forEach { $0.target = self }
    }

    static func items(_ model: Model) -> [NSMenuItem] {
        let state = switch model.state {
        case .idle: "Ready"
        case .listening: "Listening"
        case .working: "Working"
        case .paused: "Paused"
        case .waiting: "Waiting for you"
        }
        var items = [note(state)]
        if isDevelopment() { items.append(note("Development build")) }
        items += [.separator()]
        let ask = NSMenuItem(title: "Ask ClickWing…", action: #selector(showPanel), keyEquivalent: "")
        ask.subtitle = model.settings.shortcut.label
        let stop = NSMenuItem(title: "Stop", action: #selector(stopTurn), keyEquivalent: ".")
        stop.isEnabled = model.working
        if model.stopShortcutWorks { stop.subtitle = Shortcut.stop.label }
        items += [ask, stop, .separator()]
        for (mode, title, what) in [
            (Mode.background, "Background", "Works without taking over the screen"),
            (.dryRun, "Dry-run", "Says what it would do and does nothing"),
        ] {
            let item = NSMenuItem(title: title, action: #selector(setMode), keyEquivalent: "")
            item.representedObject = mode
            item.state = model.settings.mode == mode ? .on : .off
            item.toolTip = what
            items.append(item)
        }
        let engine = NSMenuItem(title: "Engine", action: nil, keyEquivalent: "")
        engine.subtitle = [model.settings.engine.label, model.settings.model].filter { !$0.isEmpty }
            .joined(separator: ", ")
        engine.submenu = NSMenu()
        for id in EngineId.hosted + (model.settings.localModels ? EngineId.local : []) {
            let item = NSMenuItem(title: id.label, action: #selector(setEngine), keyEquivalent: "")
            item.representedObject = id
            item.state = model.settings.engine == id ? .on : .off
            engine.submenu?.addItem(item)
        }
        items += [.separator(), engine]
        items += [
            NSMenuItem(title: "Allowed apps…", action: #selector(showAllowed), keyEquivalent: ""),
            NSMenuItem(title: "Settings…", action: #selector(showSettings), keyEquivalent: ","),
            NSMenuItem(title: "Set up ClickWing…", action: #selector(showSetup), keyEquivalent: ""),
            .separator(),
            NSMenuItem(title: "Quit ClickWing", action: #selector(quit), keyEquivalent: "q"),
        ]
        return items
    }

    private static func note(_ text: String) -> NSMenuItem {
        let item = NSMenuItem(title: text, action: nil, keyEquivalent: "")
        item.isEnabled = false
        return item
    }

    @objc private func showPanel() { openPanel() }
    @objc private func stopTurn() { model.stop(.menu) }
    @objc private func showAllowed() { openSettings(.allowed) }
    @objc private func showSettings() { openSettings(.engine) }
    @objc private func showSetup() { openSetup() }
    @objc private func quit() { NSApp.terminate(nil) }
    @objc private func setMode(_ item: NSMenuItem) {
        if let mode = item.representedObject as? Mode { model.change { $0.mode = mode } }
    }
    @objc private func setEngine(_ item: NSMenuItem) {
        if let engine = item.representedObject as? EngineId { model.change { $0.engine = engine } }
    }
}

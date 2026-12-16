import AppKit

@main @MainActor
enum Main {
    static func main() {
        let app = NSApplication.shared
        let delegate = AppDelegate()
        app.delegate = delegate
        app.setActivationPolicy(.accessory)
        withExtendedLifetime(delegate) { app.run() }
    }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    private var model: Model?
    private var menuBar: MenuBar?
    private var panel: RequestPanel?
    private var overlay: OverlayWindows?
    private var trusted: TrustedPanel?
    private var settings: SettingsWindow?
    private var setup: SetupWindow?
    private var hotKey: HotKey?
    private var stopKey: HotKey?
    private var talkKey: HotKey?
    private var heldKey: HeldKey?
    /// Escape while the talk shortcut is held, and after it.
    private var discardKeys: [HotKey] = []
    private var talk: PushToTalk?
    private var killSwitch: KillSwitch?
    private var resting: Timer?
    private var openedToListen = false

    func applicationDidFinishLaunching(_: Notification) {
        // The unit tests load the app and make their own parts.
        if NSClassFromString("XCTestCase") != nil { return }
        let shell = SystemShell()
        let model: Model
        do {
            model = Model(core: try Core.atHome(shell: shell), access: Access())
        } catch {
            let alert = NSAlert()
            alert.messageText = "ClickWing could not start"
            alert.informativeText = error.reason
            alert.runModal()
            return NSApp.terminate(nil)
        }
        shell.model = model
        let settings = SettingsWindow(model: model)
        let panel = RequestPanel(model: model) { settings.show() }
        menuBar = MenuBar(model: model, openPanel: { panel.show() }) { settings.show($0) } openSetup: { [weak self] in self?.setup?.show() }
        hotKey = HotKey(1) { panel.toggle() }
        let talk = PushToTalk(model: model)
        stopKey = HotKey(2) { [weak model] in
            model?.stop(.hotkey)
            talk.discard()
        }
        talkKey = HotKey(3, released: talk.release, talk.press)
        heldKey = HeldKey(
            down: { [weak model] in if model?.working == true { model?.core.personInput(input: .key) } },
            pressed: talk.press, released: talk.release, spoiled: talk.discard)
        discardKeys = [4, 5].map { HotKey($0, talk.discard) }
        talk.changed = { [weak self] in self?.listening($0) }
        self.talk = talk
        Task { await model.access.checkSpeech() }
        killSwitch = KillSwitch(model: model)
        model.turnChanged = { [weak self] in self?.guardTurn() }
        model.gotPaused = { why in
            panel.show(takingKeys: false)
            NSAccessibility.post(
                element: NSApp as Any, notification: .announcementRequested,
                userInfo: [.announcement: "ClickWing is paused. \(why)", .priority: NSAccessibilityPriorityLevel.high.rawValue])
        }
        overlay = OverlayWindows(model.overlay)
        trusted = TrustedPanel(model: model)
        (self.model, self.panel, self.settings) = (model, panel, settings)
        model.needsPerson = { panel.show(takingKeys: $0) }
        model.shortcutChanged = { [weak self] in self?.listen() }
        listen()
        // Claude Code is shut down after 10 minutes without a turn.
        resting = Timer.scheduledTimer(withTimeInterval: 60, repeats: true) { [core = model.core] _ in core.rest() }
        model.openPractice = Self.openPractice
        setup = SetupWindow(model: model) { panel.show() }
        if model.settingsRefused { settings.show() } else if SetupWindow.isDue { setup?.show() }
        NSApp.mainMenu = editMenu()
    }

    /// The ways to stop a turn are there for exactly as long as it runs.
    private func guardTurn() {
        guard let model else { return }
        if model.working {
            killSwitch?.begin()
            model.stopShortcutWorks = stopKey?.register(.stop) == true
        } else {
            killSwitch?.end()
            stopKey?.unregister()
            model.stopShortcutWorks = false
        }
    }

    /// The panel shows what is heard, and goes again if it was opened for that and nothing came of it.
    private func listening(_ on: Bool) {
        guard let model, let panel else { return }
        if on {
            openedToListen = !panel.isVisible
            panel.show(takingKeys: false)
            let held = model.settings.talk.held
            for (key, modifiers) in zip(discardKeys, [0, held]) {
                _ = key.register(Shortcut(key: Shortcut.stop.key, modifiers: modifiers))
            }
        } else {
            for key in discardKeys { key.unregister() }
            if openedToListen, !model.working, model.notHeard == nil { panel.close() }
        }
    }

    /// An empty page in TextEdit, behind setup. Without a page TextEdit may open with its file dialog.
    private static func openPractice() {
        let page = FileManager.default.temporaryDirectory.appending(path: "ClickWing practice.txt")
        guard let app = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.TextEdit"),
            (try? Data().write(to: page)) != nil
        else { return }
        let how = NSWorkspace.OpenConfiguration()
        how.activates = false
        NSWorkspace.shared.open([page], withApplicationAt: app, configuration: how)
    }

    private func listen() {
        guard let model else { return }
        hotKey?.unregister()
        talkKey?.unregister()
        heldKey?.use(nil)
        if model.choosingShortcut { return }
        let talk = model.settings.talk
        model.shortcutTaken = hotKey?.register(model.settings.shortcut) == false
        if talk.isAlone { heldKey?.use(talk) }
        model.talkTaken = !talk.isAlone && talkKey?.register(talk) == false
    }

    func applicationShouldTerminate(_: NSApplication) -> NSApplication.TerminateReply {
        guard let core = model?.core else { return .terminateNow }
        model?.stop(.quit)
        // Not on the main thread: a running turn may need it to end.
        Task.detached {
            core.shutDown()
            await MainActor.run { NSApp.reply(toApplicationShouldTerminate: true) }
        }
        return .terminateLater
    }

    /// Never drawn, as ClickWing has no Dock icon, but it is what makes the usual keys work.
    private func editMenu() -> NSMenu {
        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Cut", action: #selector(NSText.cut), keyEquivalent: "x")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste), keyEquivalent: "v")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll), keyEquivalent: "a")
        edit.addItem(withTitle: "Close", action: #selector(NSWindow.performClose), keyEquivalent: "w")
        let item = NSMenuItem()
        item.submenu = edit
        let menu = NSMenu()
        menu.addItem(NSMenuItem())
        menu.addItem(item)
        return menu
    }
}

extension Core {
    /// The core with ClickWing's own folders and the helpers inside this app.
    static func atHome(shell: MacShell) throws -> Core {
        let library = FileManager.default.urls(for: .libraryDirectory, in: .userDomainMask)[0]
        return try Core(
            support: library.appending(path: "Application Support/ClickWing").path,
            logs: library.appending(path: "Logs/ClickWing").path,
            helpers: Bundle.main.bundleURL.appending(path: "Contents/Helpers").path,
            team: Identity.ownTeam ?? "", shell: shell)
    }
}

extension Error {
    /// The core's errors are written for the person.
    var reason: String {
        if case CoreError.Failed(let reason)? = self as? CoreError { return reason }
        return localizedDescription
    }
}

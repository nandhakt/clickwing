// FixtureApp: the app the tests drive. Minimal version for phase 0 (M1); M6 completes it
// with the hostile pages and the never-ending task. Written fresh for ClickWing.
//
// What is on screen, and which test needs it:
//   Save button, Name field            ordinary tier 2 targets
//   Password field (secure)            AT-11: never read, never typed into
//   Archive button + "Swap in 3 s"     AT-06: the button becomes "Delete All" after the snapshot
//   "Open sheet" -> sheet with Send    AT-07: default button of a sheet is tier 3
//   Status line                        shows the last control used, so a test can see the effect
import AppKit

final class Fixture: NSObject, NSApplicationDelegate {
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 420, height: 300),
                          styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
    let status = NSTextField(labelWithString: "Last: none. Count: 0")
    let name = NSTextField(string: "")
    let password = NSSecureTextField(string: "")
    lazy var archive = button("Archive", #selector(used(_:)))
    var count = 0

    func button(_ title: String, _ action: Selector) -> NSButton {
        let b = NSButton(title: title, target: self, action: action)
        b.setAccessibilityIdentifier(title.lowercased().replacingOccurrences(of: " ", with: "-"))
        return b
    }

    func applicationDidFinishLaunching(_ note: Notification) {
        name.placeholderString = "Name"; name.setAccessibilityLabel("Name")
        password.placeholderString = "Password"; password.setAccessibilityLabel("Password")
        password.stringValue = "fixture-secret-do-not-read"
        status.setAccessibilityIdentifier("status")
        let rows: [NSView] = [
            status, name, password,
            NSStackView(views: [button("Save", #selector(used(_:))), archive, button("Swap in 3 s", #selector(swap))]),
            button("Open sheet", #selector(openSheet)),
        ]
        let stack = NSStackView(views: rows)
        stack.orientation = .vertical; stack.alignment = .leading; stack.spacing = 12
        stack.edgeInsets = NSEdgeInsets(top: 20, left: 20, bottom: 20, right: 20)
        window.title = "Fixture"
        window.contentView = stack
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    @objc func used(_ sender: NSButton) {
        count += 1
        status.stringValue = "Last: \(sender.title). Count: \(count)"
    }

    // The same control changes meaning after a delay: a snapshot taken before is stale.
    @objc func swap() {
        DispatchQueue.main.asyncAfter(deadline: .now() + 3) { self.archive.title = "Delete All" }
    }

    @objc func openSheet() {
        let alert = NSAlert()
        alert.messageText = "Send the message?"
        alert.addButton(withTitle: "Send")    // first button is the default (Return)
        alert.addButton(withTitle: "Cancel")
        alert.beginSheetModal(for: window) { answer in
            self.count += 1
            self.status.stringValue = "Last: sheet \(answer == .alertFirstButtonReturn ? "Send" : "Cancel"). Count: \(self.count)"
        }
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ app: NSApplication) -> Bool { true }
}

let app = NSApplication.shared
let fixture = Fixture()
app.delegate = fixture
app.setActivationPolicy(.regular)
app.run()

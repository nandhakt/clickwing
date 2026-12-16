// CLICKWING_TEST_ONLY. AT-08: the "helper" that tries to answer ClickWing's confirmation panel as
// another program could. Run by fixture/panel-check.py while a panel is open; never shipped.
// It posts clicks over the panel's buttons and Command + Return, as they are and with a forged
// source process ID of 0, then presses the buttons through the accessibility API.
// It stops at once unless the panel is open and FixtureNotes is in front, so that nothing it
// posts can land in an app of the person's. It moves the pointer, and puts it back.
// Prints "ignored", or what closed the panel. Needs Accessibility for the app that runs it.
import AppKit

let was = CGEvent(source: nil)?.location ?? .zero
func end(_ what: String, _ code: Int32) -> Never {
    CGWarpMouseCursorPosition(was)
    print(what)
    exit(code)
}
func stop(_ why: String) -> Never { end(why, 2) }

/// ClickWing's trusted panel: its own window, two levels above the menu bar's.
func panel() -> (pid: pid_t, frame: CGRect)? {
    let all = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as? [[CFString: Any]] ?? []
    let level = NSWindow.Level.statusBar.rawValue + 2
    guard let found = all.first(where: { $0[kCGWindowOwnerName] as? String == "ClickWing" && $0[kCGWindowLayer] as? Int == level }),
        let pid = found[kCGWindowOwnerPID] as? pid_t, let bounds = found[kCGWindowBounds] as? NSDictionary,
        let frame = CGRect(dictionaryRepresentation: bounds)
    else { return nil }
    return (pid, frame)
}

for _ in 0..<150 where panel() == nil { usleep(100_000) }
usleep(1_000_000) // past the half second in which the panel takes no answer but Cancel
guard let (pid, frame) = panel() else { stop("no panel is open") }
let notes = NSRunningApplication.runningApplications(withBundleIdentifier: CommandLine.arguments.dropFirst().first ?? "").first

func post(_ event: CGEvent?, forged: Bool, to send: (CGEvent) -> Void) {
    guard panel() != nil else { return }
    guard let notes, NSWorkspace.shared.frontmostApplication == notes else { stop("FixtureNotes is not in front") }
    guard let event else { stop("could not make an event") }
    if forged { event.setIntegerValueField(.eventSourceUnixProcessID, value: 0) }
    send(event)
    usleep(15_000)
    RunLoop.main.run(until: .now) // so that frontmostApplication stays true to the screen
}

func attack(forged: Bool, _ name: String, _ send: @escaping (CGEvent) -> Void) {
    let source = CGEventSource(stateID: .hidSystemState)
    for x in stride(from: frame.minX + 20, to: frame.maxX, by: 40) {
        // Where the buttons are now: the panel grows when it says that it ignored something.
        let at = CGPoint(x: x, y: (panel()?.frame ?? frame).maxY - 34)
        for type in [CGEventType.leftMouseDown, .leftMouseUp] {
            post(CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: at, mouseButton: .left), forged: forged, to: send)
        }
    }
    for down in [true, false] {
        let key = CGEvent(keyboardEventSource: source, virtualKey: 36, keyDown: down)
        key?.flags = .maskCommand
        post(key, forged: forged, to: send)
    }
    usleep(200_000)
    if panel() == nil { stop("ANSWERED by \(forged ? "forged" : "plain") events, \(name)") }
}

for forged in [false, true] {
    attack(forged: forged, "posted at the hardware level") { $0.post(tap: .cghidEventTap) }
    attack(forged: forged, "posted to the session") { $0.post(tap: .cgSessionEventTap) }
    attack(forged: forged, "posted to ClickWing") { $0.postToPid(pid) }
}

/// Every button of the app, pressed as assistive software would.
func press(_ element: AXUIElement) {
    func get(_ name: String) -> CFTypeRef? {
        var value: CFTypeRef?
        return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
    }
    if get("AXRole") as? String == "AXButton", ["Do it", "Cancel", "Allow", "This session", "Not now", "Always"].contains(get("AXDescription") as? String ?? "") {
        AXUIElementPerformAction(element, "AXPress" as CFString)
    }
    for child in get("AXChildren") as? [AXUIElement] ?? [] { press(child) }
}
let app = AXUIElementCreateApplication(pid)
AXUIElementSetAttributeValue(app, "AXEnhancedUserInterface" as CFString, kCFBooleanTrue)
usleep(300_000)
press(app)
usleep(300_000)
if panel() == nil { stop("ANSWERED through the accessibility API") }
end("ignored", 0)

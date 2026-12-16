import ApplicationServices

/// What the driver does not say about an element (spec: Target facts): whether it is the default
/// button of its window or sheet, and whether it is rich text. Reads the accessibility API only.
/// If it cannot find out, it gives the answer that has the person asked. Also built as a program
/// for the scenarios: fixture/TargetProbe/.
enum TargetProbe {
    enum Default: String { case no, window, this }

    /// The default button of the window or sheet that holds an element, against the element
    /// itself. `frame` is in screen points from the top left, as the driver gives it.
    static func defaultButton(pid: pid_t, role: String, frame: CGRect?) -> Default {
        let isButton = role.localizedCaseInsensitiveContains("button")
        let unknown: Default = isButton ? .this : .window
        guard let frame, let windows = attribute(application(pid), "AXWindows") as? [AXUIElement] else { return unknown }
        // Every sheet and window around it. A default button in any of them counts, so a wrong
        // guess about which one is in front only asks the person once more.
        let around = windows.flatMap { [$0] + sheets(of: $0) }.filter { self.frame(of: $0)?.intersects(frame) ?? true }
        let buttons = around.compactMap { element($0, "AXDefaultButton") }
        if buttons.isEmpty { return .no }
        guard isButton else { return .window }
        return buttons.contains { self.frame(of: $0).map { $0.isNear(frame) } ?? true } ? .this : .window
    }

    /// An `AXTextArea` inside web content. The driver calls every web text element `textfield`,
    /// and WebKit and Chrome give a text area and a rich text editor the same role with nothing
    /// to tell them apart, so a web text area counts too.
    static func isRichText(pid: pid_t, frame: CGRect?) -> Bool {
        guard let frame, let hit = hit(pid, CGPoint(x: frame.midX, y: frame.midY)) else { return true }
        // The point may land on text inside the editor: walk up to the text element itself.
        let text = ancestors(hit).first { ["AXTextArea", "AXTextField"].contains(role($0)) }
        guard let text else { return true }
        return role(text) == "AXTextArea" && ancestors(text).contains { role($0) == "AXWebArea" }
    }

    /// Puts the app's window at this place in front of its other windows.
    static func raiseWindow(pid: pid_t, at place: CGRect) {
        let windows = attribute(application(pid), "AXWindows") as? [AXUIElement] ?? []
        guard let window = windows.first(where: { frame(of: $0)?.isNear(place) == true }) else { return }
        AXUIElementSetAttributeValue(window, "AXMain" as CFString, kCFBooleanTrue)
        AXUIElementPerformAction(window, "AXRaise" as CFString)
    }

    private static func application(_ pid: pid_t) -> AXUIElement {
        let app = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(app, 1)
        return app
    }

    private static func hit(_ pid: pid_t, _ point: CGPoint) -> AXUIElement? {
        var found: AXUIElement?
        AXUIElementCopyElementAtPosition(application(pid), Float(point.x), Float(point.y), &found)
        return found
    }

    private static func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
        var value: CFTypeRef?
        return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
    }

    private static func element(_ from: AXUIElement, _ name: String) -> AXUIElement? {
        guard let value = attribute(from, name), CFGetTypeID(value) == AXUIElementGetTypeID() else { return nil }
        return (value as! AXUIElement)
    }

    private static func role(_ element: AXUIElement) -> String { attribute(element, "AXRole") as? String ?? "" }

    private static func sheets(of window: AXUIElement) -> [AXUIElement] {
        (attribute(window, "AXChildren") as? [AXUIElement] ?? []).filter { role($0) == "AXSheet" }
    }

    /// The element, its parent and so on up to the app.
    private static func ancestors(_ element: AXUIElement) -> [AXUIElement] {
        Array(sequence(first: element) { self.element($0, "AXParent") }.prefix(200))
    }

    private static func frame(of element: AXUIElement) -> CGRect? {
        var (origin, size) = (CGPoint.zero, CGSize.zero)
        guard let at = attribute(element, "AXPosition"), CFGetTypeID(at) == AXValueGetTypeID(),
            let by = attribute(element, "AXSize"), CFGetTypeID(by) == AXValueGetTypeID(),
            AXValueGetValue(at as! AXValue, .cgPoint, &origin), AXValueGetValue(by as! AXValue, .cgSize, &size)
        else { return nil }
        return CGRect(origin: origin, size: size)
    }
}

private extension CGRect {
    /// The same place, give or take the rounding between two readers.
    func isNear(_ other: CGRect) -> Bool { abs(midX - other.midX) <= 2 && abs(midY - other.midY) <= 2 }
}

// CLICKWING_TEST_ONLY. Stands in for the app's TargetProbe while clickwing-cli runs the
// scenarios; never shipped. Usage: TargetProbe <pid> <x> <y>
// Prints "rich" when the text element at the point (screen points, top-left origin) is
// rich text: an AXTextArea inside web content. The driver calls every web text element
// "textfield", and WebKit and Chrome both give a <textarea> and a contenteditable editor the
// role AXTextArea with no attribute that tells them apart, so a web text area counts too.
// Prints "plain" otherwise. Needs Accessibility for the app that runs it.
import ApplicationServices

let a = CommandLine.arguments
guard a.count == 4, let pid = Int32(a[1]), let x = Float(a[2]), let y = Float(a[3]) else {
    FileHandle.standardError.write("usage: TargetProbe <pid> <x> <y>\n".data(using: .utf8)!)
    exit(2)
}

func attr(_ e: AXUIElement, _ name: String) -> CFTypeRef? {
    var v: CFTypeRef?
    return AXUIElementCopyAttributeValue(e, name as CFString, &v) == .success ? v : nil
}
func role(_ e: AXUIElement) -> String { attr(e, "AXRole") as? String ?? "" }
func parent(_ e: AXUIElement) -> AXUIElement? {
    guard let p = attr(e, "AXParent"), CFGetTypeID(p) == AXUIElementGetTypeID() else { return nil }
    return (p as! AXUIElement)
}

var hit: AXUIElement?
guard AXUIElementCopyElementAtPosition(AXUIElementCreateApplication(pid), x, y, &hit) == .success else {
    print("plain")
    exit(0)
}
// The point may land on text inside the editor: walk up to the text element itself.
var e = hit
while let c = e, !["AXTextArea", "AXTextField"].contains(role(c)) { e = parent(c) }
var rich = false
if let text = e, role(text) == "AXTextArea" {
    var up = parent(text)
    while let p = up, !rich { rich = role(p) == "AXWebArea"; up = parent(p) }
}
print(rich ? "rich" : "plain")

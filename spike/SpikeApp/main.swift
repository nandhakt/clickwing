// Phase 0 throwaway (M1 and part of M2). A signed app that carries the pinned driver in
// Contents/Helpers and answers three questions, writing the evidence to the path in argv[1]:
//   1. Is the Accessibility grant attributed to this app when the bundled driver runs?
//   2. Which target facts does a snapshot of FixtureApp give?
//   3. Does an event tap receive real key presses under the Accessibility grant alone?
// Run it with: open -n build/SpikeApp.app --args /absolute/path/report.txt [tap]
// With "tap" it skips 1 and 2 and runs the key test instead: for 20 seconds it counts the
// key and pointer events two event taps receive while a person presses real keys.
// It records counts only, never which keys were pressed.
import AppKit
import ApplicationServices

let reportPath = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : NSTemporaryDirectory() + "clickwing-spike-report.txt"
var report = ""
func note(_ s: String) { report += s + "\n"; try? report.write(toFile: reportPath, atomically: true, encoding: .utf8) }

let helpers = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers")
let driver = helpers.appendingPathComponent("agent-desktop").path

// The driver writes ref maps (control labels) to disk. Keep them in a private folder and wipe it.
let driverHome = NSTemporaryDirectory() + "clickwing-spike-driver"
try? FileManager.default.removeItem(atPath: driverHome)
try! FileManager.default.createDirectory(atPath: driverHome, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])

/// Runs the bundled driver. Text goes on stdin, never in the arguments.
func drive(_ args: [String], stdin: String? = nil) -> (code: Int32, out: String) {
    let p = Process(); p.executableURL = URL(fileURLWithPath: driver); p.arguments = args
    p.environment = ProcessInfo.processInfo.environment.merging(["AGENT_DESKTOP_HOME": driverHome]) { _, new in new }
    let out = Pipe(); p.standardOutput = out; p.standardError = out
    let input = Pipe(); p.standardInput = input
    do { try p.run() } catch { return (-1, "could not start: \(error)") }
    if let stdin { input.fileHandleForWriting.write(stdin.data(using: .utf8)!) }
    input.fileHandleForWriting.closeFile()
    let data = out.fileHandleForReading.readDataToEndOfFile(); p.waitUntilExit()
    return (p.terminationStatus, String(data: data, encoding: .utf8) ?? "")
}

note("== SpikeApp \(Date()) pid \(getpid()) bundle \(Bundle.main.bundleIdentifier ?? "?")")

let tapMode = CommandLine.arguments.contains("tap")
if !tapMode {
// 1. Attribution. Asking with the prompt option puts THIS app in the Accessibility list.
let trusted = AXIsProcessTrustedWithOptions([kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary)
note("AXIsProcessTrusted (this app): \(trusted)")
for cmd in [["version"], ["status"], ["permissions"]] {
    let r = drive(cmd); note("driver \(cmd.joined(separator: " ")) -> exit \(r.code)\n\(r.out)")
}

// 2. Target facts, then one click by ref. Only meaningful once the grant is in place.
let snap = drive(["snapshot", "--app", "FixtureApp", "-i", "--compact", "--include-bounds"])
note("driver snapshot --app FixtureApp -i --compact --include-bounds -> exit \(snap.code)\n\(snap.out)")
if let range = snap.out.range(of: #"@[a-z0-9]+:e[0-9]+"#, options: .regularExpression),
   let json = try? JSONSerialization.jsonObject(with: Data(snap.out.utf8)) {
    // Find the ref of the node named "Save" by walking the tree.
    func find(_ node: Any) -> String? {
        guard let d = node as? [String: Any] else { return nil }
        if (d["name"] as? String) == "Save", let ref = d["ref_id"] as? String { return ref }
        for child in (d["children"] as? [Any]) ?? [] { if let r = find(child) { return r } }
        return nil
    }
    let tree = ((json as? [String: Any])?["data"] as? [String: Any])?["tree"]
    let ref = tree.flatMap(find) ?? String(snap.out[range])
    let click = drive(["click", ref]); note("driver click \(ref) -> exit \(click.code)\n\(click.out)")
    let after = drive(["snapshot", "--app", "FixtureApp", "--compact"]); note("snapshot after click -> exit \(after.code)\n\(after.out)")
}
}

// 3. Event taps under the grants this app has (the kill switch needs key-down and mouse-moved).
// Two taps, counted apart: listen-only (the spec's choice) and an active tap that passes every
// event through unchanged. Which of them receives real key presses under Accessibility alone
// decides whether ClickWing must also ask for Input Monitoring.
final class Counts {
    var keyDown = 0, escape = 0, doubleEscape = 0, mouseMoved = 0, synthetic = 0, disabled = 0
    var lastEscape = 0.0
}
func makeTap(_ options: CGEventTapOptions, _ counts: Counts) -> CFMachPort? {
    let mask = (1 << CGEventType.keyDown.rawValue) | (1 << CGEventType.mouseMoved.rawValue)
    return CGEvent.tapCreate(tap: .cgSessionEventTap, place: .headInsertEventTap, options: options,
                             eventsOfInterest: CGEventMask(mask), callback: { _, type, event, info in
        let c = Unmanaged<Counts>.fromOpaque(info!).takeUnretainedValue()
        if type == .tapDisabledByTimeout || type == .tapDisabledByUserInput { c.disabled += 1 }
        else if event.getIntegerValueField(.eventSourceUnixProcessID) != 0 { c.synthetic += 1 }  // not hardware
        else if type == .mouseMoved { c.mouseMoved += 1 }
        else if type == .keyDown {
            c.keyDown += 1
            if event.getIntegerValueField(.keyboardEventKeycode) == 53 {  // Escape
                c.escape += 1
                let now = ProcessInfo.processInfo.systemUptime
                if now - c.lastEscape <= 1.0 { c.doubleEscape += 1 }
                c.lastEscape = now
            }
        }
        return Unmanaged.passUnretained(event)  // never swallow, never change
    }, userInfo: Unmanaged.passUnretained(counts).toOpaque())
}
if tapMode {
    let listenCounts = Counts(), activeCounts = Counts()
    let listenTap = makeTap(.listenOnly, listenCounts), activeTap = makeTap(.defaultTap, activeCounts)
    note("AXIsProcessTrusted (this app): \(AXIsProcessTrusted())")
    note("CGPreflightListenEventAccess (Input Monitoring): \(CGPreflightListenEventAccess())")
    note("listen-only tap created: \(listenTap != nil); active pass-through tap created: \(activeTap != nil)")
    for tap in [listenTap, activeTap].compactMap({ $0 }) {
        CFRunLoopAddSource(CFRunLoopGetMain(), CFMachPortCreateRunLoopSource(nil, tap, 0), .commonModes)
        CGEvent.tapEnable(tap: tap, enable: true)
    }
    note("listening for 20 seconds: press Escape twice quickly, type a few letters, move the pointer")
    // At 15 seconds post one synthetic F19 press, a key no keyboard here has, to check that an
    // event posted by a process is told apart from hardware by its source process ID.
    DispatchQueue.main.asyncAfter(deadline: .now() + 15) {
        for down in [true, false] { CGEvent(keyboardEventSource: nil, virtualKey: 80, keyDown: down)?.post(tap: .cghidEventTap) }
    }
    CFRunLoopRunInMode(.defaultMode, 20, false)
    for (name, c) in [("listen-only", listenCounts), ("active pass-through", activeCounts)] {
        note("\(name) tap: hardware key-downs \(c.keyDown), Escape \(c.escape), double Escape within 1 s \(c.doubleEscape), pointer moves \(c.mouseMoved), events from a process (not hardware) \(c.synthetic), tap disabled by macOS \(c.disabled)")
    }
}
let left = (try? FileManager.default.subpathsOfDirectory(atPath: driverHome))?.count ?? -1
try? FileManager.default.removeItem(atPath: driverHome)
note("driver state folder: \(left) entries before the wipe; exists after the wipe: \(FileManager.default.fileExists(atPath: driverHome))")
note("== done")
exit(0)

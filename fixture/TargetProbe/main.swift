// CLICKWING_TEST_ONLY. The app's own TargetProbe (mac/ClickWing/App/TargetProbe.swift) as a
// program, for clickwing-cli's scripted shell; never shipped. Built by fixture/FixtureApp/build.sh.
// Usage: TargetProbe <pid> <role> <x> <y> <width> <height>   (screen points, top-left origin)
// Prints two words: no, window or this (the default button); rich or plain.
// With a direction after that it scrolls the area there, and prints moved, still or none.
// Needs Accessibility for the app that runs it.
import Foundation

let a = CommandLine.arguments
guard a.count == 7 || a.count == 8, let pid = pid_t(a[1]), case let n = a[3..<7].compactMap(Double.init), n.count == 4 else {
    FileHandle.standardError.write(Data("usage: TargetProbe <pid> <role> <x> <y> <width> <height>\n".utf8))
    exit(2)
}
let frame = n[2] > 0 ? CGRect(x: n[0], y: n[1], width: n[2], height: n[3]) : nil
if a.count == 8 {
    print(TargetProbe.scroll(pid: pid, frame: frame, direction: a[7]).map { $0 ? "moved" : "still" } ?? "none")
    exit(0)
}
print(TargetProbe.defaultButton(pid: pid, role: a[2], frame: frame), TargetProbe.isRichText(pid: pid, frame: frame) ? "rich" : "plain")

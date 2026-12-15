import AppKit

/// The session's shell on a real Mac. The core calls it from the turn's thread; anything that
/// needs the main thread goes there and waits.
///
/// Until the trusted panels exist (M14) every question they would ask is answered no: an app
/// must be allowed in Settings first, a consequential step is refused, and so is bringing an app
/// forward. What TargetProbe would find out (M14) is answered with the stricter of the two.
final class SystemShell: MacShell, @unchecked Sendable {
    /// Set once, before the first turn.
    @MainActor weak var model: Model?

    private func onMain<T: Sendable>(_ work: @MainActor @Sendable () -> T) -> T {
        DispatchQueue.main.sync { MainActor.assumeIsolated(work) }
    }

    func identify(app: String) -> AppIdentity? { onMain { Identity.named(app) } }

    func frontmost() -> String? {
        onMain { NSWorkspace.shared.frontmostApplication?.bundleIdentifier }
    }

    func consent(app _: String, bundleId _: String) -> Bool { false }
    func confirm(sentence _: String) -> Bool { false }
    func allowForward(app _: String) -> Bool { false }
    func bringForward(app _: String, element _: Element) -> Bool { false }
    func isDefaultButton(app _: String, element: Element) -> Bool {
        element.inDialog && element.role.lowercased().contains("button")
    }
    func isRichText(app _: String, element: Element) -> Bool { element.inWeb }

    /// Brings an app to the front. macOS 26 refuses a background app that activates another
    /// directly, but opens it when asked to.
    func activate(bundleId: String) -> Bool {
        guard open(bundleId, activates: true) else { return false }
        for _ in 0..<20 {
            if frontmost() == bundleId { return true }
            Thread.sleep(forTimeInterval: 0.1)
        }
        return false
    }

    /// What a click on its Dock icon does for an app with no window, but left in the background.
    func openWindow(bundleId: String) { _ = open(bundleId, activates: false) }

    private func open(_ bundleId: String, activates: Bool) -> Bool {
        onMain {
            guard let url = NSRunningApplication.runningApplications(withBundleIdentifier: bundleId).first?.bundleURL
            else { return false }
            let how = NSWorkspace.OpenConfiguration()
            how.activates = activates
            NSWorkspace.shared.openApplication(at: url, configuration: how)
            return true
        }
    }

    func ask(question: String, choices: [String]) -> String? {
        let reply = Reply()
        onMain {
            guard let model = self.model else { return reply.give(nil) }
            model.ask(.init(text: question, choices: choices, reply: reply))
        }
        return reply.wait()
    }

    func progress(line: String) { onMain { self.model?.progress(line) } }
    func working(app: String, window: UInt32?) { onMain { self.model?.overlay.work(in: app, window: window) } }
    func preview(window: UInt32, target: Area) { onMain { self.model?.overlay.target(target.rect, in: window) } }
    func draw(clear: Bool, shapes: [Shape]) { onMain { self.model?.draw(clear: clear, shapes) } }
}

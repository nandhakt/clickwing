import AppKit

/// The session's shell on a real Mac. The core calls it from the turn's thread; anything that
/// needs the main thread goes there and waits.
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

    // MARK: The trusted panels

    func consent(app: String, bundleId: String, teamId: String) -> Consent {
        let entry = AppEntry(name: name(app), bundleId: bundleId, teamId: teamId)
        return switch put(.consent(app: entry.name, bundleId: bundleId)) {
        case .no: .notNow
        case .once: .session
        case .always:
            // Not saved: it still holds until ClickWing quits, and Settings says why.
            onMain { self.model?.allow(entry) ?? false } ? .always : .session
        }
    }

    func confirm(about: Confirmation) -> Bool { put(.confirm(about)) != .no }
    func allowForward(app: String) -> Bool { put(.forward(app: name(app))) != .no }

    private func put(_ what: Asking.What) -> Asking.Decision {
        let reply = Reply<Asking.Decision>()
        onMain {
            guard let model = self.model else { return reply.give(.no) }
            model.put(Asking(what: what, reply: reply))
        }
        return reply.wait()
    }

    /// The app's own name, not the spelling the model used.
    private func name(_ app: String) -> String { running(app)?.localizedName ?? app }

    private func running(_ app: String) -> NSRunningApplication? {
        guard let id = identify(app: app)?.bundleId else { return nil }
        return NSRunningApplication.runningApplications(withBundleIdentifier: id).first
    }

    // MARK: Other apps

    func defaultButton(app: String, element: Element) -> DefaultButton {
        switch TargetProbe.defaultButton(pid: pid(app), role: element.role, frame: element.frame?.rect) {
        case .no: .no
        case .window: .inWindow
        case .this: .this
        }
    }

    func isRichText(app: String, element: Element) -> Bool {
        TargetProbe.isRichText(pid: pid(app), frame: element.frame?.rect)
    }

    func scroll(app: String, area: Element, direction: String) -> Bool? {
        TargetProbe.scroll(pid: pid(app), frame: area.frame?.rect, direction: direction)
    }

    private func pid(_ app: String) -> pid_t { running(app)?.processIdentifier ?? 0 }

    /// The window is raised first, so that it is the key window once its app is in front. The core
    /// checks that before it sends any key.
    func bringForward(app: String, element: Element) -> Bool {
        guard let running = running(app), let id = running.bundleIdentifier else { return false }
        if let frame = element.window.flatMap(Overlay.onScreen) {
            TargetProbe.raiseWindow(pid: running.processIdentifier, at: frame)
        }
        return activate(bundleId: id)
    }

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
        let reply = Reply<String?>()
        onMain {
            guard let model = self.model else { return reply.give(nil) }
            model.ask(.init(text: question, choices: choices, reply: reply))
        }
        return reply.wait()
    }

    func pause(why: String) { onMain { self.model?.pause(why) } }

    func hold() -> Bool {
        let reply = Reply<Bool>()
        onMain {
            guard let model = self.model else { return reply.give(false) }
            model.hold(reply)
        }
        return reply.wait()
    }

    func progress(line: String) { onMain { self.model?.progress(line) } }
    func working(app: String, window: UInt32?) { onMain { self.model?.overlay.work(in: app, window: window) } }
    func preview(window: UInt32, target: Area) { onMain { self.model?.overlay.target(target.rect, in: window) } }
    func draw(clear: Bool, shapes: [Shape]) { onMain { self.model?.draw(clear: clear, shapes) } }
}

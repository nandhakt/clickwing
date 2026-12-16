import ApplicationServices
import Carbon.HIToolbox

/// Escape twice, and the person's own keys and pointer (spec: Kill switch). An event tap that
/// only listens, open only while a turn runs, and a watchdog that pauses the turn when macOS has
/// turned the tap off.
@MainActor
final class KillSwitch {
    struct Tap {
        /// Turned on again first, if macOS turned it off.
        let alive: () -> Bool
        let close: () -> Void
    }

    static let patience: Duration = .seconds(1)

    private let model: Model
    private let open: () -> Tap?
    private var tap: Tap?
    private var downSince: ContinuousClock.Instant?
    private var watchdog: Timer?

    /// `open` is another only in a test.
    init(model: Model, open: (() -> Tap?)? = nil) {
        self.model = model
        self.open = open ?? { [core = model.core, weak model] in
            Ears(core: core) { Task { @MainActor in model?.stop(.escape) } }.open()
        }
    }

    /// Before the first step. A turn that cannot be stopped by Escape is paused from the start.
    func begin() {
        downSince = .now - Self.patience
        check()
        let watchdog = Timer(timeInterval: 0.25, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.check() }
        }
        RunLoop.main.add(watchdog, forMode: .common)
        self.watchdog = watchdog
    }

    func end() {
        watchdog?.invalidate()
        tap?.close()
        (watchdog, tap, downSince) = (nil, nil, nil)
    }

    func check(at now: ContinuousClock.Instant = .now) {
        if tap?.alive() != true {
            tap?.close()
            tap = open()
        }
        guard tap?.alive() != true else {
            downSince = nil
            return model.escapeIsBack()
        }
        let since = downSince ?? now
        downSince = since
        if now - since >= Self.patience { model.escapeIsGone(because: Self.why) }
    }

    private static var why: String {
        AXIsProcessTrusted()
            ? "macOS turned off the part of ClickWing that sees you press Escape. ClickWing goes on by itself once it is back."
            : "ClickWing cannot see you press Escape, because \(Access.pane) is off for it. It goes on by itself once you turn it on."
    }
}

/// Hears every key press, click and pointer movement in the login session, on a thread of its own:
/// a busy main thread must not delay a stop. It keeps none of them.
final class Ears: @unchecked Sendable {
    private let core: any CoreProtocol
    private let stopped: @Sendable () -> Void
    private var port: CFMachPort?
    private var lastEscape: ContinuousClock.Instant?

    init(core: any CoreProtocol, stopped: @escaping @Sendable () -> Void) { (self.core, self.stopped) = (core, stopped) }

    /// Nil when macOS does not allow it. Never asks for a permission.
    func open() -> KillSwitch.Tap? {
        guard AXIsProcessTrusted() else { return nil }
        let kinds: [CGEventType] = [.keyDown, .leftMouseDown, .rightMouseDown, .otherMouseDown, .mouseMoved, .leftMouseDragged]
        let tap = CGEvent.tapCreate(
            tap: .cgSessionEventTap, place: .headInsertEventTap, options: .listenOnly,
            eventsOfInterest: kinds.reduce(0) { $0 | 1 << $1.rawValue },
            callback: { _, type, event, me in
                if let me { Unmanaged<Ears>.fromOpaque(me).takeUnretainedValue().hear(type, event) }
                return Unmanaged.passUnretained(event)
            }, userInfo: Unmanaged.passUnretained(self).toOpaque())
        guard let tap else { return nil }
        port = tap
        nonisolated(unsafe) let port = tap
        // The thread holds this object for as long as the tap can call it.
        let thread = Thread { [self] in
            CFRunLoopAddSource(CFRunLoopGetCurrent(), CFMachPortCreateRunLoopSource(nil, port, 0), .commonModes)
            while CFMachPortIsValid(port) { CFRunLoopRunInMode(.defaultMode, 0.5, false) }
            withExtendedLifetime(self) {}
        }
        thread.name = "ClickWing kill switch"
        thread.qualityOfService = .userInteractive
        thread.start()
        return KillSwitch.Tap(
            alive: {
                if !CGEvent.tapIsEnabled(tap: port) { CGEvent.tapEnable(tap: port, enable: true) }
                return CFMachPortIsValid(port) && CGEvent.tapIsEnabled(tap: port)
            },
            close: { CFMachPortInvalidate(port) })
    }

    func hear(_ type: CGEventType, _ event: CGEvent, at now: ContinuousClock.Instant = .now) {
        if type == .tapDisabledByTimeout || type == .tapDisabledByUserInput {
            if let port { CGEvent.tapEnable(tap: port, enable: true) }
            return
        }
        // Hardware only: the driver's own keys, and any other program's, carry their process ID.
        guard event.getIntegerValueField(.eventSourceUnixProcessID) == 0 else { return }
        switch type {
        case .keyDown: key(event, now)
        case .mouseMoved, .leftMouseDragged: core.personInput(input: .move(x: event.location.x, y: event.location.y))
        default: core.personInput(input: .click)
        }
    }

    private func key(_ event: CGEvent, _ now: ContinuousClock.Instant) {
        let code = Int(event.getIntegerValueField(.keyboardEventKeycode))
        let held = event.flags.intersection([.maskCommand, .maskAlternate, .maskControl, .maskShift])
        // One key held down is not two presses.
        guard event.getIntegerValueField(.keyboardEventAutorepeat) == 0 else { return }
        let escape = code == kVK_Escape && held.isEmpty
        if escape, let last = lastEscape, now - last <= .seconds(1) {
            lastEscape = nil
            core.stop(by: StopRoute.escape.rawValue)
            stopped()
        } else {
            lastEscape = escape ? now : nil
        }
        // The keys that put another app in front: the app switcher, and moving between spaces.
        // ponytail: a trackpad swipe between spaces is not seen; it would need private event types.
        let arrows = [kVK_LeftArrow, kVK_RightArrow, kVK_UpArrow, kVK_DownArrow]
        let switches = code == kVK_Tab && held.contains(.maskCommand) || arrows.contains(code) && held == .maskControl
        core.personInput(input: switches ? .switch : .key)
    }
}

/// How the person stopped a turn, for the action log.
enum StopRoute: String { case escape, hotkey, menu, panel, voice, quit }

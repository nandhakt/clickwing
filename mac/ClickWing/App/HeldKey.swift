import ApplicationServices
import Carbon.HIToolbox

/// Push-to-talk on one modifier key, held alone (spec: Speech). macOS has no hotkey for that, so a
/// tap that only listens sees it. Between uses it gets modifier keys and nothing else. Other keys
/// and clicks are looked at only while the key is down, to know that it is used for something
/// else, and are not kept.
@MainActor
final class HeldKey {
    struct Stroke {
        var type: CGEventType
        var code: UInt32 = 0
        var flags: CGEventFlags = []
        var pid: Int64 = 0
    }

    typealias Open = @MainActor (_ kinds: [CGEventType], _ hear: @escaping @MainActor (Stroke) -> Void) -> KillSwitch.Tap?

    private enum State { case up, waiting(Task<Void, Never>), held }

    private let (down, pressed, released, spoiled): (() -> Void, () -> Void, () -> Void, () -> Void)
    private let open: Open
    private let patience: Duration
    private var shortcut: Shortcut?
    private var state = State.up
    private var modifiers: KillSwitch.Tap?
    private var others: KillSwitch.Tap?
    private var watchdog: Timer?

    /// `down` comes at once, `pressed` once the key was down long enough to be meant, and then one
    /// of `released` and `spoiled`, which is another key or a click.
    init(
        patience: Duration = .milliseconds(250), open: @escaping Open = HeldKey.listen,
        down: @escaping () -> Void = {}, pressed: @escaping () -> Void, released: @escaping () -> Void,
        spoiled: @escaping () -> Void
    ) {
        (self.patience, self.open) = (patience, open)
        (self.down, self.pressed, self.released, self.spoiled) = (down, pressed, released, spoiled)
    }

    /// Nil turns it off.
    func use(_ shortcut: Shortcut?) {
        end(spoiled)
        modifiers?.close()
        watchdog?.invalidate()
        (self.shortcut, modifiers, watchdog) = (shortcut, nil, nil)
        guard shortcut != nil else { return }
        check()
        // The permission can come later, and macOS can turn a tap off.
        watchdog = .scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.check() }
        }
        watchdog?.tolerance = 1
    }

    private func check() {
        if modifiers?.alive() == true { return }
        modifiers?.close()
        modifiers = open([.flagsChanged]) { [weak self] in self?.hear($0) }
    }

    func hear(_ stroke: Stroke) {
        guard stroke.pid == 0, let shortcut, let key = Shortcut.alone[shortcut.key] else { return }
        guard stroke.type == .flagsChanged else { return end(spoiled) }
        let isDown = stroke.flags.rawValue & key.mark != 0
        let all: CGEventFlags = [.maskAlternate, .maskCommand, .maskControl, .maskShift, .maskSecondaryFn]
        let others = !stroke.flags.intersection(all.subtracting(key.flag)).isEmpty
        if case .up = state {
            if stroke.code == shortcut.key, isDown, !others { begin() }
        } else if !isDown {
            end(released)
        } else if others || stroke.code != shortcut.key {
            end(spoiled)
        }
    }

    private func begin() {
        others = open([.keyDown, .leftMouseDown, .rightMouseDown, .otherMouseDown]) { [weak self] in self?.hear($0) }
        down()
        state = .waiting(
            Task { [weak self, patience] in
                try? await Task.sleep(for: patience)
                guard let self, !Task.isCancelled else { return }
                state = .held
                pressed()
            })
    }

    /// Before the key was down long enough nothing has begun, so nothing is said.
    private func end(_ how: () -> Void) {
        others?.close()
        others = nil
        let was = state
        state = .up
        switch was {
        case .up: break
        case .waiting(let task): task.cancel()
        case .held: how()
        }
    }

    /// Nil without the Accessibility permission. Never asks for one.
    private static func listen(_ kinds: [CGEventType], _ hear: @escaping @MainActor (Stroke) -> Void) -> KillSwitch.Tap? {
        final class Box {
            let hear: @MainActor (Stroke) -> Void
            init(_ hear: @escaping @MainActor (Stroke) -> Void) { self.hear = hear }
        }
        guard AXIsProcessTrusted() else { return nil }
        let box = Unmanaged.passRetained(Box(hear))
        let tap = CGEvent.tapCreate(
            tap: .cgSessionEventTap, place: .headInsertEventTap, options: .listenOnly,
            eventsOfInterest: kinds.reduce(0) { $0 | 1 << $1.rawValue },
            callback: { _, type, event, box in
                // Macs turn a tap off now and then; the watchdog turns it on again.
                if let box, type != .tapDisabledByTimeout, type != .tapDisabledByUserInput {
                    let stroke = Stroke(
                        type: type, code: UInt32(event.getIntegerValueField(.keyboardEventKeycode)), flags: event.flags,
                        pid: event.getIntegerValueField(.eventSourceUnixProcessID))
                    let hear = Unmanaged<Box>.fromOpaque(box).takeUnretainedValue()
                    MainActor.assumeIsolated { hear.hear(stroke) }
                }
                return Unmanaged.passUnretained(event)
            }, userInfo: box.toOpaque())
        guard let tap, let source = CFMachPortCreateRunLoopSource(nil, tap, 0) else {
            box.release()
            return nil
        }
        CFRunLoopAddSource(CFRunLoopGetMain(), source, .commonModes)
        return KillSwitch.Tap(
            alive: {
                if !CGEvent.tapIsEnabled(tap: tap) { CGEvent.tapEnable(tap: tap, enable: true) }
                return CFMachPortIsValid(tap) && CGEvent.tapIsEnabled(tap: tap)
            },
            close: {
                guard CFMachPortIsValid(tap) else { return }
                CFMachPortInvalidate(tap)
                // Not now: this may be running inside the tap's own callback.
                DispatchQueue.main.async { box.release() }
            })
    }
}

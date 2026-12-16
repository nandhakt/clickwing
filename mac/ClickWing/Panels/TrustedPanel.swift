import Carbon.HIToolbox
import Observation
import SwiftUI

/// The consent, bring-forward and confirmation panels (spec: Policy gate). One window above
/// everything else of ClickWing's, with one question at a time.
///
/// Only the person can answer it. Every key and mouse event is checked before anything in the
/// window sees it, and an answer counts only while a checked event is being handled: a press
/// through the accessibility API comes with no event, so it does nothing.
class TrustedPanel: NSPanel {
    @MainActor @Observable
    final class Status {
        /// False for the first half second: a click or key meant for the app below does not count.
        fileprivate(set) var ready = false
        /// Seconds until a confirmation cancels itself.
        fileprivate(set) var left: Int?
        /// Another program tried to answer.
        fileprivate(set) var ignored = false
        /// Where the buttons are, from the top left: which one a refused click was for.
        @ObservationIgnored fileprivate var buttons: [Asking.Decision: CGRect] = [:]
        @ObservationIgnored fileprivate var refused = 0

        init(ready: Bool = false, left: Int? = nil, ignored: Bool = false) {
            (self.ready, self.left, self.ignored) = (ready, left, ignored)
        }
    }

    private static let settling: TimeInterval = 0.5
    /// Seconds. Only a test changes it.
    var patience: TimeInterval = 30

    private let model: Model
    private(set) var status = Status()
    private var fromPerson = false
    private var clock: Timer?
    private var opened = ContinuousClock.now

    init(model: Model) {
        self.model = model
        super.init(
            contentRect: .zero, styleMask: [.nonactivatingPanel, .borderless, .fullSizeContentView],
            backing: .buffered, defer: true)
        level = OverlayWindows.trusted
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient]
        (isOpaque, backgroundColor, hasShadow) = (false, .clear, true)
        (hidesOnDeactivate, isReleasedWhenClosed, isMovableByWindowBackground) = (false, false, true)
        model.askingChanged = { [weak self] in self?.refresh() }
    }

    override var canBecomeKey: Bool { true }

    // MARK: Who is asking

    /// Whether an event came from a keyboard, mouse or trackpad: macOS writes the process that
    /// posted an event into it, and there is none for real input.
    static func isHardware(_ event: NSEvent) -> Bool { source(event) == 0 }

    private static func source(_ event: NSEvent) -> pid_t? {
        event.cgEvent.map { pid_t(truncatingIfNeeded: $0.getIntegerValueField(.eventSourceUnixProcessID)) }
    }

    private static let input: NSEvent.EventTypeMask = [
        .leftMouseDown, .leftMouseUp, .leftMouseDragged, .rightMouseDown, .rightMouseUp, .rightMouseDragged,
        .otherMouseDown, .otherMouseUp, .otherMouseDragged, .keyDown, .keyUp, .flagsChanged,
    ]

    override func sendEvent(_ event: NSEvent) {
        guard Self.input.contains(NSEvent.EventTypeMask(type: event.type)) else { return super.sendEvent(event) }
        checked(event) {
            if event.type != .keyDown || !answered(by: event) { super.sendEvent(event) }
        }
    }

    /// A key with Command comes here and not to `sendEvent`.
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        var used = true
        checked(event) { used = answered(by: event) || super.performKeyEquivalent(with: event) }
        return used
    }

    private func checked(_ event: NSEvent, _ handle: () -> Void) {
        guard Self.isHardware(event) else {
            if [.leftMouseDown, .keyDown].contains(event.type) { status.ignored = true }
            if let meant = meant(by: event) { refuse(meant, .process(Self.source(event))) }
            return
        }
        let outer = fromPerson
        fromPerson = true
        defer { fromPerson = outer }
        handle()
    }

    private func answered(by event: NSEvent) -> Bool {
        guard let decision = Self.key(event) else { return false }
        // A key held down from before is not an answer.
        if decision == .no || !event.isARepeat { choose(decision) }
        return true
    }

    private static func key(_ event: NSEvent) -> Asking.Decision? {
        let held = event.modifierFlags.intersection([.command, .shift, .option, .control])
        return switch (Int(event.keyCode), held) {
        case (kVK_Escape, []): .no
        case (kVK_Return, .command), (kVK_ANSI_KeypadEnter, .command): .once
        default: nil
        }
    }

    /// The button that a key or a click is for.
    private func meant(by event: NSEvent) -> Asking.Decision? {
        switch event.type {
        case .keyDown: return Self.key(event)
        case .leftMouseDown:
            let at = CGPoint(x: event.locationInWindow.x, y: frame.height - event.locationInWindow.y)
            return status.buttons.first { $0.value.contains(at) }?.key
        default: return nil
        }
    }

    private func refuse(_ decision: Asking.Decision, _ source: Asking.Source) {
        status.refused += 1
        if status.refused <= 100 { model.logAnswer(decision, from: source, .refused) }
    }

    /// The only way to an answer, for the keys and for the buttons.
    private func choose(_ decision: Asking.Decision) {
        guard fromPerson else { return refuse(decision, .accessibility) }
        guard decision == .no || status.ready else { return model.logAnswer(decision, from: .hardware, .tooSoon) }
        model.logAnswer(decision, from: .hardware, .answered)
        model.decide(decision)
    }

    // MARK: Showing it

    private func refresh() {
        clock?.invalidate()
        guard let asking = model.asking else { return orderOut(nil) }
        (status, opened) = (Status(), .now)
        let view = TrustedView(
            what: asking.what, status: status, provider: model.settings.engine.provider,
            local: onThisMac(settings: model.settings)
        ) { [weak self] in self?.choose($0) }
        let host = NSHostingController(rootView: view)
        host.sizingOptions = .preferredContentSize
        contentViewController = host
        title = TrustedView.title(asking.what)
        tick()
        let clock = Timer(timeInterval: 0.1, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.tick() }
        }
        RunLoop.main.add(clock, forMode: .common)
        self.clock = clock

        host.view.layoutSubtreeIfNeeded()
        setContentSize(host.view.fittingSize)
        place(about: asking.what)
        makeKeyAndOrderFront(nil)
        makeFirstResponder(nil) // Space presses no button until the person moves to one
    }

    private func tick() {
        let passed = (ContinuousClock.now - opened) / .seconds(1)
        if !status.ready, passed >= Self.settling { status.ready = true }
        guard case .confirm = model.asking?.what else { return }
        let left = Int((patience - passed).rounded(.up))
        if status.left != left { status.left = left }
        if left <= 0 {
            model.logAnswer(.no, from: .timer, .answered)
            model.decide(.no)
        }
    }

    /// On the display the target is on, beside the target and not over it.
    private func place(about what: Asking.What) {
        var target: CGRect?
        if case .confirm(let about) = what { target = about.target.map { OverlayWindows.fromTop($0.rect) } }
        let point = target.map { CGPoint(x: $0.midX, y: $0.midY) } ?? NSEvent.mouseLocation
        guard let screen = NSScreen.screens.first(where: { $0.frame.contains(point) }) ?? NSScreen.main else { return }
        setFrameOrigin(Self.origin(for: frame.size, in: screen.visibleFrame, avoiding: target))
    }

    static func origin(for size: CGSize, in area: CGRect, avoiding target: CGRect?) -> CGPoint {
        let gap = RK.space.s40
        let (left, middle, right) = (area.minX + gap, area.midX - size.width / 2, area.maxX - size.width - gap)
        let (high, low) = (area.maxY - area.height / 5 - size.height, area.minY + gap)
        let places = [middle, right, left].flatMap { x in [high, low].map { CGPoint(x: x, y: $0) } }
        let room = target?.insetBy(dx: -gap / 2, dy: -gap / 2)
        return places.first { room?.intersects(CGRect(origin: $0, size: size)) != true } ?? places[0]
    }

    /// It grows downwards, when it has something to add.
    override func setFrame(_ new: NSRect, display: Bool) {
        var new = new
        if isVisible { new.origin.y = frame.maxY - new.height }
        super.setFrame(new, display: display)
    }
}

/// DESIGN.md, section 5: `ink` on `bg`, flat buttons, and nothing from the model but its reason.
struct TrustedView: View {
    let what: Asking.What
    let status: TrustedPanel.Status
    let provider: String
    let local: Bool
    var choose: (Asking.Decision) -> Void = { _ in }

    static func title(_ what: Asking.What) -> String {
        switch what {
        case .consent(let app, _): "Let ClickWing use \(app)?"
        case .forward(let app): "ClickWing needs to bring \(app) to the front to type here. Allow for this turn?"
        case .confirm(let about): about.sentence
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: RK.space.s12) {
            switch what {
            case .consent(_, let bundleId): consent(bundleId)
            case .forward: forward
            case .confirm(let about): confirm(about)
            }
            if status.ignored {
                help("Another program tried to answer. Only your own keyboard, mouse or trackpad can.")
            }
            buttons
        }
        .padding(RK.space.s16)
        .frame(width: Metrics.trustedWidth, alignment: .leading)
        .surface(RK.color.bg, border: RK.color.lineCard, radius: RK.radius.card)
    }

    // MARK: The three questions

    @ViewBuilder private func consent(_ bundleId: String) -> some View {
        HStack(spacing: RK.space.s12) {
            if let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundleId) {
                Image(nsImage: NSWorkspace.shared.icon(forFile: url.path)).resizable()
                    .frame(width: Metrics.trustedIcon, height: Metrics.trustedIcon).accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 0) {
                heading
                Text(verbatim: bundleId).type(RK.type.code).foregroundStyle(RK.color.inkMuted)
            }
        }
        plain("It can read what \(Self.app(what)) shows and act in it. "
            + (local ? "What it reads stays on this Mac." : "What it reads goes to \(provider)."))
        help("This session lasts until you quit ClickWing. Always can be undone in Settings, under Allowed apps.")
    }

    @ViewBuilder private var forward: some View {
        heading
        plain("This field only takes real key presses. ClickWing types with \(Self.app(what)) in front, then gives "
            + "the front back to the app you are in.")
    }

    @ViewBuilder private func confirm(_ about: Confirmation) -> some View {
        heading
        if let detail = about.detail {
            scrolling {
                Text(verbatim: detail).type(RK.type.code).foregroundStyle(RK.color.ink)
                    .textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading).padding(RK.space.s12)
            }
            .surface(RK.color.bgSubtle, border: RK.color.line, radius: RK.radius.tile)
        }
        if let reason = about.reason, !reason.isEmpty {
            VStack(alignment: .leading, spacing: RK.space.s6) {
                AgentTag(text: "Model says")
                Text(verbatim: reason).type(RK.type.label).foregroundStyle(RK.color.purpleInk)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    // MARK: Parts

    private var heading: some View {
        Text(verbatim: Self.title(what)).type(RK.type.body, weight: .semibold).foregroundStyle(RK.color.ink)
            .fixedSize(horizontal: false, vertical: true).accessibilityAddTraits(.isHeader)
    }

    private func plain(_ text: String) -> some View {
        Text(verbatim: text).type(RK.type.ui).foregroundStyle(RK.color.inkSecondary)
            .fixedSize(horizontal: false, vertical: true)
    }

    private func help(_ text: String) -> some View {
        Text(verbatim: text).type(RK.component.helpText).foregroundStyle(RK.color.inkMuted)
            .fixedSize(horizontal: false, vertical: true)
    }

    /// All of it can be read, however long it is.
    private func scrolling(@ViewBuilder _ text: () -> some View) -> some View {
        ViewThatFits(in: .vertical) {
            text()
            ScrollView { text() }
        }
        .frame(maxHeight: Metrics.panelTextHeight)
        .fixedSize(horizontal: false, vertical: true)
    }

    private var buttons: some View {
        HStack(spacing: RK.space.s8) {
            if let left = status.left { help("Cancels itself in \(left) s").monospacedDigit() }
            Spacer(minLength: 0)
            switch what {
            case .consent:
                button("Not now", "Esc", .no)
                button("Always", nil, .always)
                button("This session", "⌘↩", .once)
            case .forward:
                button("Not now", "Esc", .no)
                button("Allow", "⌘↩", .once)
            case .confirm:
                button("Cancel", "Esc", .no)
                button("Do it", "⌘↩", .once)
            }
        }
    }

    private func button(_ name: String, _ key: String?, _ decision: Asking.Decision) -> some View {
        Button { choose(decision) } label: {
            HStack(alignment: .firstTextBaseline, spacing: RK.space.s8) {
                Text(name)
                if let key { Text(key).type(RK.type.code) }
            }
        }
        .buttonStyle(RKButtonStyle(kind: decision == .once ? .primary : .secondary, large: true))
        .disabled(decision != .no && !status.ready)
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { status.buttons[decision] = $0 }
        .accessibilityLabel(name)
        .accessibilityHint(decision == .once ? "Press Command Return" : decision == .no ? "Press Escape" : "")
    }

    private static func app(_ what: Asking.What) -> String {
        switch what {
        case .consent(let app, _), .forward(let app): app
        case .confirm: ""
        }
    }
}

import AppKit
import Observation

/// What is drawn over the screen during a turn (spec: Working indicator, Overlay). Held in
/// memory only. Rectangles are in screen points from the main display's top left corner, as the
/// accessibility tree and the window list give them.
@MainActor @Observable
final class Overlay {
    /// A part of a window, kept by its place in the window so that it moves with it.
    struct Mark {
        let window: UInt32
        let offset: CGRect
        var shape: Shape?

        func rect(in frame: CGRect) -> CGRect { offset.offsetBy(dx: frame.minX, dy: frame.minY) }
    }

    /// What the working pill says.
    enum Pill { case working, paused, noEscape }

    var pill = Pill.working { didSet { changed() } }
    private(set) var working = false
    /// The app the turn is in. None until the first step.
    private(set) var app: String?
    private(set) var window: UInt32?
    /// Dry-run: what the steps would have acted on.
    private(set) var targets: [Mark] = []
    /// What the confirmation panel asks about.
    private(set) var asked: Mark?
    /// What the model drew.
    private(set) var shapes: [Mark] = []
    /// Where the windows above are now. One that is closed, minimised or on another space is
    /// missing, and what belongs to it is not drawn.
    private(set) var frames: [UInt32: CGRect] = [:]
    /// ClickWing's own windows: the model never draws over them.
    private(set) var ours: [CGRect] = []
    /// For each window above, those of ClickWing's that are in front of it: its own outlines stop
    /// there, and go on over one that is behind.
    private(set) var inFront: [UInt32: [CGRect]] = [:]

    @ObservationIgnored var changed: () -> Void = {}
    @ObservationIgnored private let frameOf: (UInt32) -> CGRect?
    @ObservationIgnored private let above: (UInt32) -> Set<UInt32>

    init(
        frameOf: @escaping (UInt32) -> CGRect? = Overlay.onScreen,
        above: @escaping (UInt32) -> Set<UInt32> = Overlay.windowsAbove
    ) { (self.frameOf, self.above) = (frameOf, above) }

    var isEmpty: Bool { !working && targets.isEmpty }

    // MARK: The turn

    func begin() {
        (working, app, window, targets, shapes, asked) = (true, nil, nil, [], [], nil)
        pill = .working
        update()
    }

    /// The model's drawings go when the turn ends. Dry-run's targets stay to be looked at, until
    /// the request panel is closed or the next turn starts.
    func end() {
        (working, app, window, shapes, asked) = (false, nil, nil, [], nil)
        update()
    }

    func work(in app: String, window: UInt32?) {
        guard working else { return }
        (self.app, self.window) = (app, window)
        update()
    }

    func target(_ rect: CGRect, in window: UInt32) {
        guard working, let mark = mark(rect, in: window) else { return }
        targets.append(mark)
        update()
    }

    /// The confirmation's target, while its panel is open; nil once it is answered.
    func ask(_ rect: CGRect?, in window: UInt32 = 0) {
        asked = rect.flatMap { mark($0, in: window) }
        update()
    }

    private func mark(_ rect: CGRect, in window: UInt32) -> Mark? {
        frameOf(window).map { Mark(window: window, offset: rect.offsetBy(dx: -$0.minX, dy: -$0.minY)) }
    }

    func clearTargets() {
        guard !working else { return }
        targets = []
        update()
    }

    func add(_ new: [Shape]) {
        for shape in new {
            guard working, let frame = frameOf(shape.window) else { continue }
            let offset = switch shape.place {
            case .screen(let area): area.rect.offsetBy(dx: -frame.minX, dy: -frame.minY)
            case .window(let part):
                CGRect(
                    x: part.x * frame.width, y: part.y * frame.height,
                    width: part.width * frame.width, height: part.height * frame.height)
            }
            shapes.append(Mark(window: shape.window, offset: offset, shape: shape))
        }
        update()
    }

    func clearModel() {
        shapes = []
        update()
    }

    // MARK: Where the windows are

    private func update() {
        follow()
        changed()
    }

    /// Looks again at where every window is.
    func follow(ours: [UInt32: CGRect] = [:]) {
        let ids = Set([window].compactMap(\.self) + (targets + shapes + [asked].compactMap(\.self)).map(\.window))
        let now = ids.reduce(into: [:]) { $0[$1] = frameOf($1) }
        if now != frames { frames = now }
        let all = ours.sorted { $0.key < $1.key }
        if all.map(\.value) != self.ours { self.ours = all.map(\.value) }
        var front: [UInt32: [CGRect]] = [:]
        for id in now.keys where !all.isEmpty {
            let above = above(id)
            front[id] = all.filter { above.contains($0.key) }.map(\.value)
        }
        if front != inFront { inFront = front }
    }

    /// A window's frame, if it is on screen. Needs no permission: no title or picture is read.
    nonisolated static func onScreen(_ window: UInt32) -> CGRect? {
        guard let list = CGWindowListCopyWindowInfo(.optionIncludingWindow, window) as? [[CFString: Any]],
            let found = list.first, found[kCGWindowIsOnscreen] as? Bool == true,
            let bounds = found[kCGWindowBounds] as? NSDictionary
        else { return nil }
        return CGRect(dictionaryRepresentation: bounds)
    }

    /// The windows in front of this one.
    nonisolated static func windowsAbove(_ window: UInt32) -> Set<UInt32> {
        let list = CGWindowListCopyWindowInfo(.optionOnScreenAboveWindow, window) as? [[CFString: Any]] ?? []
        return Set(list.compactMap { $0[kCGWindowNumber] as? UInt32 })
    }
}

extension Area {
    var rect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
}

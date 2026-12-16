import SwiftUI

/// The overlay on one display (DESIGN.md, section 5). Two layers that never look alike: the
/// model's shapes below, in purple with an AgentTag; ClickWing's own outlines and the working
/// pill above, in its colours.
struct OverlayView: View {
    let overlay: Overlay
    /// This display, and the part of it without the menu bar and the Dock.
    let screen: CGRect
    let visible: CGRect
    let isMain: Bool

    var body: some View {
        ZStack {
            ForEach(overlay.shapes.indices, id: \.self) { i in
                let mark = overlay.shapes[i]
                if let frame = overlay.frames[mark.window], let shape = mark.shape {
                    ModelShape(shape: shape, rect: here(mark.rect(in: frame)), window: here(frame))
                        .clipShape(Window(rect: here(frame)))
                        .mask(Around(holes: overlay.ours.map(here)))
                }
            }
            let targets = overlay.targets + [overlay.asked].compactMap(\.self)
            ForEach(targets.indices, id: \.self) { i in
                let mark = targets[i]
                if let frame = overlay.frames[mark.window] {
                    Outline(rect: here(mark.rect(in: frame)).insetBy(dx: -line, dy: -line), radius: RK.radius.button)
                        .stroke(RK.color.link, width: line)
                        .mask(Around(holes: inFront(of: mark.window)))
                }
            }
            if let frame = workingIn, let window = overlay.window {
                Outline(rect: here(frame), radius: RK.radius.card).stroke(RK.color.link, width: line)
                    .mask(Around(holes: inFront(of: window)))
            }
            if overlay.working, showsPill {
                Color.clear.overlay(alignment: .top) {
                    WorkingPill(app: overlay.app, pill: overlay.pill).padding(.top, visible.minY - screen.minY + RK.space.s12)
                }
                .mask(Around(holes: overlay.ours.map(here)))
            }
        }
        .frame(width: screen.width, height: screen.height)
        .clipped()
    }

    private let line = RK.component.outlineTrusted

    private var workingIn: CGRect? { overlay.working ? overlay.window.flatMap { overlay.frames[$0] } : nil }

    /// On the display the window is on, or on the main one.
    private var showsPill: Bool {
        guard let frame = workingIn else { return isMain }
        return screen.contains(CGPoint(x: frame.midX, y: frame.midY)) || isMain && !onAnyDisplay(frame)
    }

    private func onAnyDisplay(_ frame: CGRect) -> Bool {
        NSScreen.screens.contains { OverlayWindows.fromTop($0.frame).contains(CGPoint(x: frame.midX, y: frame.midY)) }
    }

    private func inFront(of window: UInt32) -> [CGRect] { (overlay.inFront[window] ?? []).map(here) }

    private func here(_ rect: CGRect) -> CGRect { rect.offsetBy(dx: -screen.minX, dy: -screen.minY) }
}

/// Says that a turn is running, and in which app. It cannot be turned off.
struct WorkingPill: View {
    let app: String?
    let pill: Overlay.Pill

    private var words: String {
        let place = app.map { " in \($0)" } ?? ""
        return switch pill {
        case .working: "ClickWing is working\(place). Press Escape twice to stop"
        case .paused: "ClickWing is paused\(place). Press Escape twice to stop"
        case .noEscape: "ClickWing is paused\(place). Stop it from the menu bar"
        }
    }

    var body: some View {
        Text(verbatim: words)
            .type(RK.type.ui, weight: .semibold)
            .foregroundStyle(RK.color.onPrimary)
            .lineLimit(1)
            .padding(.vertical, RK.space.s6)
            .padding(.horizontal, RK.space.s16)
            .background(RK.color.primary, in: Capsule())
            .fixedSize()
    }
}

/// One shape from the model. Always purple, always with an AgentTag that says "AI".
private struct ModelShape: View {
    let shape: Shape
    let rect: CGRect
    let window: CGRect

    var body: some View {
        switch shape.kind {
        case .outline:
            Outline(rect: rect.insetBy(dx: -line, dy: -line), radius: RK.radius.button).stroke(ink, width: line)
            tag(at: rect.minX, rect.minY - RK.space.s6, above: true)
        case .arrow:
            // It points up at the target from the lower right, or from the side that has room.
            let up = rect.maxY + Metrics.arrowLength < window.maxY
            let tip = CGPoint(x: rect.midX, y: up ? rect.maxY + RK.space.s4 : rect.minY - RK.space.s4)
            let right = tip.x + Metrics.arrowLength < window.maxX
            let end = CGPoint(x: tip.x + (right ? 1 : -1) * Metrics.arrowLength, y: tip.y + (up ? 1 : -1) * Metrics.arrowLength)
            Arrow(tip: tip, end: end, head: Metrics.arrowHead).stroke(ink, style: .init(lineWidth: line, lineCap: .round, lineJoin: .round))
            tag(at: end.x, end.y, above: !up)
        case .label:
            // On an element it sits above; at a point it starts there.
            if case .screen = shape.place {
                tag(at: rect.minX, rect.minY - RK.space.s4, above: rect.minY - window.minY > RK.space.s40)
            } else {
                tag(at: rect.minX, rect.minY, above: false)
            }
        case .checklist:
            placed(at: rect.minX, rect.minY, above: false) { checklist }
        }
    }

    private let ink = RK.color.purpleInk
    private let line = RK.component.outlineModel

    private func tag(at x: CGFloat, _ y: CGFloat, above: Bool) -> some View {
        placed(at: x, y, above: above) {
            AgentTag(text: shape.text.isEmpty ? "AI" : "AI: \(shape.text)", width: Metrics.overlayLabelWidth)
        }
    }

    /// The contract puts no limit on a checklist's items; the window has room for this many.
    private var checklist: some View {
        VStack(alignment: .leading, spacing: RK.space.s6) {
            AgentTag(text: shape.text.isEmpty ? "AI" : "AI: \(shape.text)", width: Metrics.overlayLabelWidth)
            ForEach(Array(shape.items.prefix(20).enumerated()), id: \.offset) { _, item in
                HStack(alignment: .firstTextBaseline, spacing: RK.space.s8) {
                    Text("•")
                    Text(item).frame(maxWidth: Metrics.overlayLabelWidth, alignment: .leading)
                }
                .type(RK.type.ui).foregroundStyle(ink)
            }
        }
        .fixedSize()
        .padding(RK.space.s12)
        .background(RK.color.bg, in: RoundedRectangle(cornerRadius: RK.radius.field))
        .overlay(RoundedRectangle(cornerRadius: RK.radius.field).strokeBorder(ink, lineWidth: line))
    }

    /// A view with its top left corner at a point, or its bottom left one if `above`, moved as
    /// far as it must be to stay inside the window.
    private func placed(at x: CGFloat, _ y: CGFloat, above: Bool, @ViewBuilder _ view: () -> some View) -> some View {
        Color.clear.overlay(alignment: .topLeading) {
            view()
                .alignmentGuide(.leading) { -max(window.minX, min(x, window.maxX - $0.width)) }
                .alignmentGuide(.top) { -max(window.minY, min(above ? y - $0.height : y, window.maxY - $0.height)) }
        }
    }
}

private struct Outline: SwiftUI.Shape {
    let rect: CGRect
    let radius: CGFloat

    func path(in _: CGRect) -> Path { Path(roundedRect: rect, cornerRadius: radius) }

    /// Inside the rectangle's edge.
    func stroke(_ color: Color, width: CGFloat) -> some View {
        Outline(rect: rect.insetBy(dx: width / 2, dy: width / 2), radius: radius).stroke(color, lineWidth: width)
    }
}

private struct Window: SwiftUI.Shape {
    let rect: CGRect
    func path(in _: CGRect) -> Path { Path(rect) }
}

/// Everything but these rectangles.
private struct Around: SwiftUI.Shape {
    let holes: [CGRect]

    func path(in all: CGRect) -> Path {
        holes.reduce(into: Path(all)) { path, hole in path = path.subtracting(Path(hole)) }
    }
}

private struct Arrow: SwiftUI.Shape {
    let tip: CGPoint
    let end: CGPoint
    let head: CGFloat

    func path(in _: CGRect) -> Path {
        let (across, down): (CGFloat, CGFloat) = (end.x > tip.x ? 1 : -1, end.y > tip.y ? 1 : -1)
        return Path { path in
            path.move(to: end)
            path.addLine(to: tip)
            path.move(to: CGPoint(x: tip.x + across * head, y: tip.y))
            path.addLine(to: tip)
            path.addLine(to: CGPoint(x: tip.x, y: tip.y + down * head))
        }
    }
}

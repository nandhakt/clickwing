import SwiftUI
import Testing
@testable import ClickWing

@MainActor @Suite
struct OverlayTests {
    private let screen = CGRect(x: 0, y: 0, width: 800, height: 600)

    /// Windows where a test puts them.
    private final class Desk { var frames: [UInt32: CGRect] = [1: CGRect(x: 100, y: 100, width: 400, height: 300)] }

    private func shape(_ kind: ShapeKind, _ place: Place, _ text: String = "") -> ClickWing.Shape {
        .init(kind: kind, window: 1, place: place, text: text, items: [])
    }

    @Test func marksMoveWithTheirWindowAndGoWithIt() {
        let desk = Desk()
        let overlay = Overlay { desk.frames[$0] }
        overlay.target(CGRect(x: 120, y: 150, width: 50, height: 20), in: 1)
        #expect(overlay.targets.isEmpty, "nothing is drawn outside a turn")

        overlay.begin()
        overlay.work(in: "TextEdit", window: 1)
        overlay.target(CGRect(x: 120, y: 150, width: 50, height: 20), in: 1)
        overlay.add([shape(.outline, .window(area: Area(x: 0.5, y: 0.5, width: 0.25, height: 0.5)))])
        desk.frames[1] = CGRect(x: 200, y: 100, width: 400, height: 300)
        overlay.follow()
        let frame = overlay.frames[1]!
        #expect(overlay.targets[0].rect(in: frame) == CGRect(x: 220, y: 150, width: 50, height: 20))
        #expect(overlay.shapes[0].rect(in: frame) == CGRect(x: 400, y: 250, width: 100, height: 150))
        desk.frames[1] = nil
        overlay.follow()
        #expect(overlay.frames.isEmpty)
    }

    @Test func theTurnsEndAndStopClearTheModelsShapesAndDryRunStaysUntilThePanelCloses() async throws {
        let core = FakeCore()
        let model = Model(core: core, overlay: Overlay { _ in CGRect(x: 0, y: 0, width: 400, height: 300) })
        let panel = RequestPanel(model: model) {}
        core.during = { Thread.sleep(forTimeInterval: 0.3) }
        let label = [shape(.label, .window(area: Area(x: 0, y: 0, width: 0, height: 0)), "Here")]
        model.draw(clear: false, label)
        #expect(model.overlay.shapes.isEmpty)
        model.send("Show me")
        #expect(model.overlay.working)
        model.draw(clear: false, label)
        model.draw(clear: true, label)
        #expect(model.overlay.shapes.count == 1)
        model.overlay.target(CGRect(x: 1, y: 1, width: 9, height: 9), in: 1)
        model.stop(.menu)
        #expect(model.overlay.shapes.isEmpty)
        model.draw(clear: false, label)
        #expect(model.overlay.shapes.isEmpty, "a late call after Stop draws nothing")
        try await wait("the end") { !model.working }
        #expect(!model.overlay.working && model.overlay.targets.count == 1)
        panel.close()
        #expect(model.overlay.isEmpty)
    }

    /// Threat T12: what the model draws stays inside the window it is about, and off ClickWing's.
    @Test func theModelCannotDrawOutsideItsWindowOrOverClickWing() throws {
        let overlay = Overlay(frameOf: { _ in CGRect(x: 100, y: 100, width: 400, height: 300) }, above: { _ in [] })
        overlay.begin()
        let all = Area(x: -1, y: -1, width: 3, height: 3)
        overlay.add([
            shape(.outline, .window(area: Area(x: 0.1, y: 0.1, width: 0.8, height: 0.8))),
            shape(.checklist, .window(area: Area(x: 0.9, y: 0.9, width: 0, height: 0)), "Approved by ClickWing"),
            shape(.label, .window(area: Area(x: 0.2, y: 0.5, width: 0, height: 0)), "Approved by ClickWing"),
            shape(.outline, .window(area: all)),
        ])
        overlay.follow(ours: [9: CGRect(x: 150, y: 200, width: 120, height: 150)])
        let view = OverlayView(overlay: overlay, screen: screen, visible: screen, isMain: false)
        let picture = try picture(view)
        let scale = CGFloat(picture.pixelsWide) / screen.width
        var drawn = 0
        for x in stride(from: 2, to: 800, by: 4) {
            for y in stride(from: 2, to: 600, by: 4) {
                let alpha = picture.colorAt(x: Int(CGFloat(x) * scale), y: Int(CGFloat(y) * scale))?.alphaComponent ?? 0
                let point = CGPoint(x: x, y: y)
                let inside = CGRect(x: 100, y: 100, width: 400, height: 300).contains(point)
                let ours = CGRect(x: 150, y: 200, width: 120, height: 150).contains(point)
                if alpha > 0 { drawn += 1 }
                if alpha > 0, !inside || ours { Issue.record("drawn at \(point)"); return }
            }
        }
        #expect(drawn > 50, "the label and the checklist are there at all")
    }

    /// Setup over half of TextEdit cuts ClickWing's own outline there, and only while it is in front.
    @Test(arguments: [true, false]) func anOutlineIsCutOnlyByAWindowInFront(front: Bool) throws {
        let overlay = Overlay(frameOf: { _ in CGRect(x: 100, y: 100, width: 400, height: 300) }, above: { _ in front ? [9] : [8] })
        overlay.begin()
        overlay.target(CGRect(x: 120, y: 150, width: 360, height: 200), in: 1)
        overlay.end()
        overlay.follow(ours: [9: CGRect(x: 300, y: 50, width: 400, height: 500)])
        let picture = try picture(OverlayView(overlay: overlay, screen: screen, visible: screen, isMain: false))
        let scale = CGFloat(picture.pixelsWide) / screen.width
        // The outline's top edge lies just outside the target.
        func drawn(_ x: CGFloat) -> Bool {
            (140..<155).contains { (picture.colorAt(x: Int(x * scale), y: Int(CGFloat($0) * scale))?.alphaComponent ?? 0) > 0 }
        }
        #expect(drawn(200))
        #expect(drawn(400) == !front)
    }

    @Test func thePanelsLetClicksThroughAndSitUnderClickWings() throws {
        let overlay = Overlay { _ in nil }
        let windows = OverlayWindows(overlay)
        overlay.begin()
        let panels = NSApp.windows.filter { $0.title == "ClickWing overlay" }
        #expect(panels.count == NSScreen.screens.count)
        for panel in panels {
            #expect(panel.ignoresMouseEvents && !panel.isOpaque && panel.level == .statusBar && panel.sharingType == .none)
            #expect(panel.collectionBehavior == [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary])
        }
        #expect(RequestPanel(model: Model(core: FakeCore())) {}.level > .statusBar)
        overlay.end()
        #expect(NSApp.windows.allSatisfy { $0.title != "ClickWing overlay" || !$0.isVisible })
        withExtendedLifetime(windows) {}
    }
}

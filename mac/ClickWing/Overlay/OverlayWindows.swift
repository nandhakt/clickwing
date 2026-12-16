import SwiftUI

/// One transparent, click-through panel for each display, there only while something is drawn.
@MainActor
final class OverlayWindows {
    /// Where ClickWing's own panels go: the overlay never covers them.
    static let above = NSWindow.Level(NSWindow.Level.statusBar.rawValue + 1)

    /// The trusted panel: nothing of ClickWing's covers it either.
    static let trusted = NSWindow.Level(above.rawValue + 1)

    private let overlay: Overlay
    private var panels: [NSPanel] = []
    private var following: Timer?

    init(_ overlay: Overlay) {
        self.overlay = overlay
        overlay.changed = { [weak self] in self?.update() }
        NotificationCenter.default.addObserver(
            forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main
        ) { [weak self] _ in MainActor.assumeIsolated { self?.rebuild() } }
    }

    private func update() {
        if overlay.isEmpty {
            following?.invalidate()
            (following, panels) = (nil, panels.reduce(into: []) { $1.close() })
        } else if panels.isEmpty {
            rebuild()
            // The windows may move, and nothing says so.
            following = .scheduledTimer(withTimeInterval: 0.05, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.follow() }
            }
        }
        follow()
    }

    private func follow() {
        let ours = NSApp.windows.filter { $0.isVisible && $0.level == .normal }
        overlay.follow(ours: ours.reduce(into: [:]) { $0[UInt32($1.windowNumber)] = Self.fromTop($1.frame) })
    }

    private func rebuild() {
        for panel in panels { panel.close() }
        panels = overlay.isEmpty ? [] : NSScreen.screens.map(panel)
    }

    private func panel(for screen: NSScreen) -> NSPanel {
        let panel = NSPanel(
            contentRect: screen.frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        (panel.isOpaque, panel.backgroundColor, panel.hasShadow) = (false, .clear, false)
        (panel.ignoresMouseEvents, panel.hidesOnDeactivate, panel.isReleasedWhenClosed) = (true, false, false)
        panel.level = .statusBar
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]
        panel.sharingType = .none
        panel.title = "ClickWing overlay"
        let view = OverlayView(
            overlay: overlay, screen: Self.fromTop(screen.frame), visible: Self.fromTop(screen.visibleFrame),
            isMain: screen == NSScreen.screens.first)
        panel.contentView = NSHostingView(rootView: view)
        panel.setFrame(screen.frame, display: true)
        panel.orderFrontRegardless()
        return panel
    }

    /// AppKit counts up from the main display's bottom left corner; the overlay counts down from
    /// its top left.
    static func fromTop(_ rect: CGRect) -> CGRect {
        let height = NSScreen.screens.first?.frame.height ?? 0
        return CGRect(x: rect.minX, y: height - rect.maxY, width: rect.width, height: rect.height)
    }
}

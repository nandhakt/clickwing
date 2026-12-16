import SwiftUI

/// ClickWing's logo near the top of the screen, for as long as it listens or works and a moment
/// after (spec: The floating logo). It cannot be turned off.
@MainActor
final class FloatingLogo {
    /// Its buttons work at the first click, though it never takes the keyboard.
    private final class Host: NSHostingView<LogoView> {
        override func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }
    }

    let panel = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
    private var watching: Task<Void, Never>?

    init(model: Model, open: @escaping () -> Void, stop: @escaping () -> Void) {
        // Clicks beside the logo go to what is under it: macOS sends none to a clear part.
        (panel.isOpaque, panel.backgroundColor, panel.hasShadow) = (false, .clear, false)
        (panel.hidesOnDeactivate, panel.isReleasedWhenClosed) = (false, false)
        panel.level = OverlayWindows.above
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]
        panel.title = "ClickWing status"
        panel.contentView = Host(rootView: LogoView(model: model, open: open, stop: stop))
        watching = Task { [weak self] in
            for await shown in Observations({ model.sign != nil }) { self?.show(shown) }
        }
    }

    private func show(_ on: Bool) {
        guard on else { return panel.orderOut(nil) }
        guard !panel.isVisible else { return }
        let mouse = NSEvent.mouseLocation
        if let area = (NSScreen.screens.first { $0.frame.contains(mouse) } ?? .main)?.visibleFrame {
            let size = CGSize(width: Metrics.logoAreaWidth, height: Metrics.logoAreaHeight)
            panel.setFrame(CGRect(x: area.midX - size.width / 2, y: area.maxY - size.height, width: size.width, height: size.height), display: true)
        }
        panel.orderFrontRegardless()
    }
}

struct LogoView: View {
    let model: Model
    var open: () -> Void = {}
    var stop: () -> Void = {}

    var body: some View {
        VStack(spacing: RK.space.s8) {
            if let sign = model.sign {
                Button(action: open) {
                    Image("Logo/mark").resizable().frame(width: Metrics.logo, height: Metrics.logo)
                }
                .buttonStyle(.plain).accessibilityLabel("Open ClickWing").tooltip("Open ClickWing")
                .padding(.bottom, RK.space.s8) // the logo's clear space: a third of its width
                pill(sign.word)
                if let line = sign.line {
                    // Verbatim, as it may be what the person said.
                    Text(verbatim: line).type(RK.type.label).foregroundStyle(RK.color.ink)
                        .multilineTextAlignment(.center).lineLimit(2)
                        .padding(.vertical, RK.space.s4).padding(.horizontal, RK.space.s12)
                        .surface(RK.color.bg, border: RK.color.lineCard, radius: RK.radius.field)
                }
            }
        }
        .padding(.top, RK.space.s16)
        .frame(width: Metrics.logoAreaWidth, height: Metrics.logoAreaHeight, alignment: .top)
        .onChange(of: model.sign) { _, sign in
            // Not while the microphone is open: it would hear VoiceOver.
            if let sign, !model.listening {
                AccessibilityNotification.Announcement([sign.word, sign.line].compactMap(\.self).joined(separator: ". ")).post()
            }
        }
    }

    private func pill(_ word: String) -> some View {
        HStack(spacing: RK.space.s8) {
            Text(verbatim: word).type(RK.type.ui, weight: .semibold).lineLimit(1)
            if model.listening || model.working {
                Button(action: stop) {
                    RoundedRectangle(cornerRadius: RK.radius.progress).frame(width: Metrics.stopSquare, height: Metrics.stopSquare)
                        .padding(RK.space.s6).contentShape(Rectangle())
                }
                    .buttonStyle(.plain).disabled(model.stopping).accessibilityLabel("Stop")
                    .tooltip(model.working ? "Stop, or press Escape twice" : "Stop, or press Escape")
            }
        }
        .foregroundStyle(RK.color.onPrimary)
        .frame(height: RK.size.controlHeight).padding(.horizontal, RK.space.s16)
        .background(RK.color.primary, in: Capsule())
        .zIndex(1)
    }
}

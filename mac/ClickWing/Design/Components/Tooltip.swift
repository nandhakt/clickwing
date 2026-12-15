import SwiftUI

/// DESIGN.md, Tooltip: on every icon-only control, on hover and on keyboard focus.
private struct Tooltip: ViewModifier {
    let text: String
    @FocusState private var focused: Bool
    @State private var hovering = false
    @State private var shown = false

    func body(content: Content) -> some View {
        content
            .focused($focused)
            .onHover { hovering = $0 }
            .task(id: hovering || focused) {
                shown = false
                guard hovering || focused else { return }
                try? await Task.sleep(for: Metrics.tooltipDelay)
                shown = !Task.isCancelled
            }
            .overlay(alignment: .bottomTrailing) {
                if shown {
                    Text(text).type(RK.component.tooltipText).foregroundStyle(RK.color.bg).fixedSize()
                        .padding(.vertical, RK.space.s4)
                        .padding(.horizontal, RK.space.s8)
                        .background(RK.color.ink, in: RoundedRectangle(cornerRadius: RK.component.tooltipRadius))
                        .alignmentGuide(.bottom) { $0[.top] - RK.space.s4 }
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                }
            }
            .zIndex(shown ? .greatestFiniteMagnitude : 0)
    }
}

extension View {
    func tooltip(_ text: String) -> some View { modifier(Tooltip(text: text)) }
}

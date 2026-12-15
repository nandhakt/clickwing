import SwiftUI

/// DESIGN.md, StatusChip: an engine's or the app's state, in one or two words.
struct StatusChip: View {
    enum Kind { case progress, ready, attention, failed, neutral }

    let kind: Kind
    let text: String

    var body: some View {
        Chip(text: text, ink: ink) {
            Circle().fill(ink).frame(width: Metrics.chipDot, height: Metrics.chipDot)
        }
    }

    private var ink: Color {
        switch kind {
        case .progress: RK.color.blueInk
        case .ready: RK.color.greenInk
        case .attention: RK.color.amberInk
        case .failed: RK.color.redInk
        case .neutral: RK.color.neutralInk
        }
    }
}

/// DESIGN.md, AgentTag: marks what the model wrote. The only use of purple.
struct AgentTag: View {
    var text = "AI"
    /// On the overlay, where a long text wraps at this width.
    var width: CGFloat?

    var body: some View {
        Chip(text: text, ink: RK.color.purpleInk, width: width) {
            Rectangle().fill(RK.color.purpleInk)
                .frame(width: Metrics.chipDot, height: Metrics.chipDot)
                .rotationEffect(.degrees(45))
        }
    }
}

/// The shape both share: the ink on `bg`, with the ink mixed into the border.
private struct Chip<Mark: View>: View {
    let text: String
    let ink: Color
    var width: CGFloat?
    @ViewBuilder let mark: Mark

    var body: some View {
        HStack(spacing: RK.space.s6) {
            mark.accessibilityHidden(true)
            if let width {
                Text(text).type(RK.type.chip).foregroundStyle(ink).frame(maxWidth: width, alignment: .leading)
                    .fixedSize()
            } else {
                Text(text).type(RK.type.chip).foregroundStyle(ink).fixedSize()
            }
        }
        .padding(.vertical, Metrics.chipPadding)
        .padding(.horizontal, RK.space.s8)
        .surface(
            RK.color.bg, border: RK.color.bg.mix(with: ink, by: RK.component.chipBorderMix), radius: RK.radius.button)
        .accessibilityElement(children: .combine)
    }
}

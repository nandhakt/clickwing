import SwiftUI

/// DESIGN.md, BlockButton: the logo cube as a button, for empty states and onboarding's last
/// step. Never in the consent or confirmation panels.
struct BlockButtonStyle: ButtonStyle {
    @Environment(\.accessibilityReduceMotion) private var still

    func makeBody(configuration: Configuration) -> some View {
        let shape = RoundedRectangle(cornerRadius: Metrics.blockRadius)
        let down = configuration.isPressed ? Metrics.blockDepth : 0
        return configuration.label
            .type(RK.type.ui, weight: .semibold)
            .foregroundStyle(RK.color.onPrimary)
            .padding(.horizontal, RK.space.s24)
            .frame(height: Metrics.blockHeight)
            .background(RK.color.blockTop, in: shape)
            .overlay(shape.strokeBorder(RK.color.blockSide, lineWidth: Metrics.blockBorder))
            .offset(x: -down, y: down)
            .background(shape.fill(RK.color.blockSide).offset(x: -Metrics.blockDepth, y: Metrics.blockDepth))
            .padding([.leading, .bottom], Metrics.blockDepth)
            .contentShape(.focusEffect, shape)
            .animation(still ? nil : .snappy(duration: 0.1), value: configuration.isPressed)
    }
}

import SwiftUI

/// DESIGN.md, BlockButton: the logo cube as a button, for empty states and onboarding's last
/// step. Never in the consent or confirmation panels.
struct BlockButtonStyle: ButtonStyle {
    @Environment(\.accessibilityReduceMotion) private var still

    func makeBody(configuration: Configuration) -> some View {
        let shape = RoundedRectangle(cornerRadius: RK.component.blockButtonRadius)
        let down = configuration.isPressed ? RK.component.blockButtonDepth : 0
        return configuration.label
            .type(RK.type.ui, weight: .semibold)
            .foregroundStyle(RK.color.onPrimary)
            .padding(.horizontal, RK.space.s24)
            .frame(height: RK.component.blockButtonHeight)
            .background(RK.color.blockTop, in: shape)
            .overlay(shape.strokeBorder(RK.color.blockSide, lineWidth: RK.component.blockButtonBorder))
            .offset(x: -down, y: down)
            .background(shape.fill(RK.color.blockSide).offset(x: -RK.component.blockButtonDepth, y: RK.component.blockButtonDepth))
            .padding([.leading, .bottom], RK.component.blockButtonDepth)
            .contentShape(.focusEffect, shape)
            .animation(still ? nil : .snappy(duration: 0.1), value: configuration.isPressed)
    }
}

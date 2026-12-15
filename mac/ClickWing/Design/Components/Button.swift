import SwiftUI

/// DESIGN.md, Button: primary (one per view), secondary and ghost, flat.
struct RKButtonStyle: ButtonStyle {
    enum Kind { case primary, secondary, ghost }

    let kind: Kind
    var large = false
    @Environment(\.isEnabled) private var enabled
    @State private var hovering = false

    func makeBody(configuration: Configuration) -> some View {
        let shape = RoundedRectangle(cornerRadius: RK.radius.button)
        return configuration.label
            .type(RK.type.ui, weight: kind == .primary ? .semibold : nil)
            .foregroundStyle(ink)
            .padding(.horizontal, kind == .ghost ? RK.space.s8 : RK.space.s14)
            .frame(height: large ? RK.size.controlHeightLg : RK.size.controlHeight)
            .background(hovering || configuration.isPressed ? pressed : fill, in: shape)
            .overlay(shape.strokeBorder(kind == .secondary ? RK.color.lineStrong : fill, lineWidth: RK.component.borderWidth))
            .contentShape(shape)
            .contentShape(.focusEffect, shape)
            .onHover { hovering = $0 && enabled }
    }

    private var ink: Color {
        guard enabled else { return RK.color.inkFaint }
        switch kind {
        case .primary: return RK.color.onPrimary
        case .secondary: return RK.color.ink
        case .ghost: return RK.color.inkSecondary
        }
    }

    private var fill: Color {
        switch kind {
        case .primary: enabled ? RK.color.primary : RK.color.bgMuted
        case .secondary: RK.color.bg
        case .ghost: Color.clear
        }
    }

    private var pressed: Color {
        kind == .primary ? (enabled ? RK.color.blockSide : RK.color.bgMuted) : RK.color.bgMuted
    }
}

extension ButtonStyle where Self == RKButtonStyle {
    static var rkPrimary: RKButtonStyle { .init(kind: .primary) }
    static var rkSecondary: RKButtonStyle { .init(kind: .secondary) }
    static var rkGhost: RKButtonStyle { .init(kind: .ghost) }
}

/// An icon-only button: the label goes to VoiceOver and the Tooltip.
struct IconButton: View {
    let icon: String
    let label: String
    var kind = RKButtonStyle.Kind.ghost
    let action: () -> Void

    var body: some View {
        Button(action: action) { Icon(name: icon) }
            .buttonStyle(RKButtonStyle(kind: kind))
            .accessibilityLabel(label)
            .tooltip(label)
    }
}

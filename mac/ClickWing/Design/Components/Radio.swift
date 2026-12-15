import SwiftUI

/// DESIGN.md, Checkbox and Radio: one choice of several. The whole row is the control.
struct Radio: View {
    let label: String
    var description: String?
    let selected: Bool
    let action: () -> Void
    @FocusState private var focused: Bool

    var body: some View {
        Button(action: action) {
            HStack(alignment: .top, spacing: Metrics.radioGap) {
                dot
                VStack(alignment: .leading, spacing: 0) {
                    Text(label).type(RK.type.ui).foregroundStyle(RK.color.ink)
                    if let description {
                        Text(description).type(Metrics.smallText).foregroundStyle(RK.color.inkMuted)
                    }
                }
                Spacer(minLength: 0)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .focused($focused)
        .focusEffectDisabled()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(description.map { "\(label). \($0)" } ?? label)
        .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction(.default, action)
    }

    private var dot: some View {
        ZStack {
            if selected {
                Circle().fill(RK.color.blockSide).offset(x: -Metrics.radioEdge, y: Metrics.radioEdge)
                Circle().fill(RK.color.blockTop)
                Circle().strokeBorder(RK.color.blockSide, lineWidth: Metrics.radioBorder)
                Circle().fill(RK.color.onPrimary).frame(width: Metrics.radioDot, height: Metrics.radioDot)
            } else {
                Circle().fill(RK.color.bg)
                Circle().strokeBorder(RK.color.lineStrong, lineWidth: Metrics.radioBorder)
            }
        }
        .frame(width: Metrics.radio, height: Metrics.radio)
        .overlay {
            if focused {
                Circle().inset(by: -Metrics.focusRing).stroke(RK.color.primary, lineWidth: Metrics.radioFocus)
            }
        }
    }
}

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
            HStack(alignment: .top, spacing: RK.component.choiceGap) {
                dot
                VStack(alignment: .leading, spacing: 0) {
                    Text(label).type(RK.type.ui).foregroundStyle(RK.color.ink)
                    if let description {
                        Text(description).type(RK.component.helpText).foregroundStyle(RK.color.inkMuted)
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
                Circle().fill(RK.color.blockSide).offset(x: -RK.component.choiceEdge, y: RK.component.choiceEdge)
                Circle().fill(RK.color.blockTop)
                Circle().strokeBorder(RK.color.blockSide, lineWidth: RK.component.choiceBorder)
                Circle().fill(RK.color.onPrimary).frame(width: Metrics.radioDot, height: Metrics.radioDot)
            } else {
                Circle().fill(RK.color.bg)
                Circle().strokeBorder(RK.color.lineControl, lineWidth: RK.component.choiceBorder)
            }
        }
        .frame(width: RK.component.choiceSize, height: RK.component.choiceSize)
        .overlay {
            if focused {
                Circle().inset(by: -RK.component.focusRing).stroke(RK.color.link, lineWidth: RK.component.choiceFocus)
            }
        }
    }
}

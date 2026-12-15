import SwiftUI

/// DESIGN.md, Card and panel.
struct Card<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: RK.space.s14) { content }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.vertical, RK.space.s14)
            .padding(.horizontal, RK.space.s16)
            .surface(RK.color.bg, border: RK.color.lineCard, radius: RK.radius.card)
            .compositingGroup() // one shadow, for the card and not for what is in it
            .shadow(RK.shadow.card)
    }
}

/// A setting that applies at once: a label, what it does, and a switch.
struct SwitchRow: View {
    let label: String
    let description: String
    var chip: StatusChip?
    @Binding var on: Bool

    var body: some View {
        Toggle(isOn: $on) {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: RK.space.s8) {
                    Text(label).type(RK.type.ui).foregroundStyle(RK.color.ink)
                    chip
                }
                Text(description).type(RK.component.helpText).foregroundStyle(RK.color.inkMuted)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .toggleStyle(.switch)
        .tint(RK.color.primary)
        .accessibilityLabel(label)
        .accessibilityHint(description)
    }
}

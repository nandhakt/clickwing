import SwiftUI

struct TabItem<ID: Hashable>: Identifiable {
    let id: ID
    let label: String
    let summary: String?
    /// Keys and shortcuts are set in the code style.
    var code = false
    let icon: String
    let line: Color
    let fill: Color
}

/// DESIGN.md, VerticalTabs: the sections of the Settings window. Up and down move between them.
struct VerticalTabs<ID: Hashable>: View {
    let items: [TabItem<ID>]
    @Binding var selection: ID
    @FocusState private var focused: Bool

    var body: some View {
        VStack(spacing: RK.space.s4) {
            ForEach(items) { item in
                Button { selection = item.id } label: { tab(item) }
                    .buttonStyle(.plain)
                    .focusable(false)
                    .accessibilityLabel(item.summary.map { "\(item.label). \($0)" } ?? item.label)
                    .accessibilityAddTraits(item.id == selection ? .isSelected : [])
            }
            Spacer(minLength: 0)
        }
        .padding(RK.space.s6)
        .frame(width: Metrics.tabsWidth)
        .surface(
            RK.color.bgSubtle, border: focused ? RK.color.link : RK.color.lineStrong,
            radius: RK.component.tabsRadius)
        .focusable()
        .focused($focused)
        .focusEffectDisabled()
        .onMoveCommand { move($0 == .up ? -1 : $0 == .down ? 1 : 0) }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Settings sections")
    }

    private func move(_ by: Int) {
        guard let at = items.firstIndex(where: { $0.id == selection }) else { return }
        selection = items[min(max(at + by, 0), items.count - 1)].id
    }

    private func tab(_ item: TabItem<ID>) -> some View {
        let on = item.id == selection
        let shape = RoundedRectangle(cornerRadius: RK.radius.tile)
        return HStack(spacing: RK.space.s12) {
            DuotoneIcon(
                name: item.icon, line: on ? RK.color.link : item.line, fill: on ? RK.color.highlight : item.fill)
            VStack(alignment: .leading, spacing: 0) {
                Text(item.label).type(RK.type.ui, weight: on ? .semibold : nil).foregroundStyle(RK.color.ink)
                if let summary = item.summary {
                    Text(summary).type(item.code ? RK.type.code : RK.component.helpText).foregroundStyle(RK.color.inkMuted).lineLimit(1)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, RK.space.s12)
        .frame(minHeight: RK.component.tabHeight)
        .background {
            if on {
                shape.fill(RK.color.blockSecondarySide).offset(x: -RK.component.tabEdge, y: RK.component.tabEdge)
                shape.fill(RK.color.blockSecondaryTop)
                shape.strokeBorder(RK.color.lineStrong, lineWidth: RK.component.borderWidth)
            }
        }
        .contentShape(Rectangle())
    }
}

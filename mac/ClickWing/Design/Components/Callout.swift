import SwiftUI

/// DESIGN.md, Callout: the one coloured card. It leads with a bold phrase.
struct Callout<Actions: View>: View {
    enum Kind { case notice, info, success }

    let kind: Kind
    let title: String
    let text: String
    @ViewBuilder var actions: Actions

    var body: some View {
        HStack(alignment: .top, spacing: RK.space.s12) {
            icon
            VStack(alignment: .leading, spacing: RK.space.s8) {
                VStack(alignment: .leading, spacing: 0) {
                    Text(title).type(RK.type.ui, weight: .semibold)
                    Text(verbatim: text).type(RK.type.label).textSelection(.enabled)
                }
                .foregroundStyle(RK.color.ink)
                .fixedSize(horizontal: false, vertical: true)
                actions
            }
            Spacer(minLength: 0)
        }
        .padding(.vertical, RK.space.s14)
        .padding(.horizontal, RK.space.s16)
        .surface(fill, border: line, radius: RK.radius.card)
        .accessibilityElement(children: .contain)
    }

    @ViewBuilder private var icon: some View {
        switch kind {
        case .notice: DuotoneIcon(name: "warning", line: RK.color.iconAmber, fill: RK.color.iconAmberFill)
        case .info: DuotoneIcon(name: "info", line: RK.color.iconBlue, fill: RK.color.iconBlueFill)
        case .success: DuotoneIcon(name: "check-circle", line: RK.color.iconGreen, fill: RK.color.iconGreenFill)
        }
    }

    private var fill: Color {
        switch kind {
        case .notice: RK.color.noticeBg
        case .info: RK.color.infoBg
        case .success: RK.color.successBg
        }
    }

    private var line: Color {
        switch kind {
        case .notice: RK.color.noticeLine
        case .info: RK.color.infoLine
        case .success: RK.color.successLine
        }
    }
}

extension Callout where Actions == EmptyView {
    init(kind: Kind, title: String, text: String) {
        self.init(kind: kind, title: title, text: text) { EmptyView() }
    }
}

import SwiftUI

/// One type style from the tokens.
struct TypeStyle {
    let family: String
    let size: CGFloat
    let lineHeight: CGFloat
    let weight: Font.Weight
}

struct ShadowStyle {
    let color: Color
    let radius: CGFloat
    let x: CGFloat
    let y: CGFloat
}

extension View {
    func type(_ style: TypeStyle, weight: Font.Weight? = nil) -> some View {
        font(.custom(style.family, fixedSize: style.size).weight(weight ?? style.weight))
            .lineHeight(.exact(points: style.lineHeight))
    }

    func shadow(_ style: ShadowStyle) -> some View {
        shadow(color: style.color, radius: style.radius, x: style.x, y: style.y)
    }

    /// A filled, rounded shape with a thin border: fields, cards, chips and callouts.
    func surface(_ fill: Color, border: Color, radius: CGFloat) -> some View {
        background(fill, in: RoundedRectangle(cornerRadius: radius))
            .overlay(RoundedRectangle(cornerRadius: radius).strokeBorder(border, lineWidth: RK.component.borderWidth))
    }
}

/// A Phosphor icon in one colour, for actions. Decorative: its control carries the label.
struct Icon: View {
    let name: String
    var size = Metrics.actionIcon

    var body: some View {
        Image("Icons/\(name)").resizable().frame(width: size, height: size).accessibilityHidden(true)
    }
}

/// A Phosphor duotone icon, for navigation and callouts.
struct DuotoneIcon: View {
    let name: String
    let line: Color
    let fill: Color
    var size = RK.component.iconSize

    var body: some View {
        ZStack {
            Icon(name: "\(name)-fill", size: size).foregroundStyle(fill)
            Icon(name: "\(name)-line", size: size).foregroundStyle(line)
        }
    }
}

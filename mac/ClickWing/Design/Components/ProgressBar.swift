import SwiftUI

/// DESIGN.md, ProgressBar: the speech model's download, and how far setup is.
struct ProgressBar: View {
    let label: String
    /// 0 to 1. Green once it is 1.
    let done: Double

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: RK.radius.progress)
        GeometryReader { space in
            shape.fill(done < 1 ? RK.color.progressBlue : RK.color.progressGreen)
                .frame(width: space.size.width * min(max(done, 0), 1))
        }
        .frame(height: RK.component.progressHeight)
        .background(RK.color.bgTrack, in: shape)
        .clipShape(shape)
        .accessibilityRepresentation { ProgressView(label, value: min(max(done, 0), 1)) }
    }
}

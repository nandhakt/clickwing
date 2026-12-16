import SwiftUI

/// DESIGN.md, FormField: a label, a text box, and one line of help or of how to fix an error.
struct FormField: View {
    let label: String
    @Binding var text: String
    var placeholder = ""
    var help: String?
    var error: String?
    /// Keys, addresses and model names.
    var code = false
    /// An API key: never shown.
    var masked = false
    var onSubmit: () -> Void = {}

    var body: some View {
        VStack(alignment: .leading, spacing: RK.space.s6) {
            Text(label).type(RK.component.fieldLabel).foregroundStyle(RK.color.ink).accessibilityHidden(true)
            TextBox(
                label: label, text: $text, placeholder: placeholder, code: code, masked: masked,
                wrong: error != nil, onSubmit: onSubmit)
            if let line = error ?? help {
                Text(line).type(RK.component.helpText)
                    .foregroundStyle(error == nil ? RK.color.inkMuted : RK.color.dangerText)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// The text box alone, where a label would repeat what is already said. VoiceOver reads `label`.
struct TextBox: View {
    let label: String
    @Binding var text: String
    var placeholder = ""
    var code = false
    var masked = false
    var wrong = false
    /// Takes the keys when it appears.
    var focusFirst = false
    var onSubmit: () -> Void = {}
    @FocusState private var focused: Bool

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: RK.radius.field)
        Group {
            if masked {
                SecureField("", text: $text)
            } else {
                TextField("", text: $text)
            }
        }
        .textFieldStyle(.plain)
        .type(code ? RK.type.code : RK.component.fieldText)
        .foregroundStyle(RK.color.ink)
        .tint(RK.color.link)
        .focused($focused)
        .onSubmit(onSubmit)
        .accessibilityLabel(label)
        .accessibilityHint(placeholder)
        .onAppear { focused = focusFirst }
        // Drawn here: AppKit draws a field's own placeholder, and its title, in its own colour.
        .background(alignment: .leading) {
            if text.isEmpty {
                Text(placeholder).type(code ? RK.type.code : RK.component.fieldText)
                    .foregroundStyle(RK.color.inkMuted).lineLimit(1).accessibilityHidden(true)
            }
        }
        .padding(.horizontal, RK.space.s12)
        .frame(height: RK.size.fieldHeight)
        .background(RK.color.bg, in: shape)
        .overlay(shape.strokeBorder(border, lineWidth: RK.component.borderWidth))
        .background {
            if focused {
                shape.inset(by: -RK.component.focusRing)
                    .fill(RK.color.link.opacity(RK.component.focusRingOpacity))
            }
        }
    }

    private var border: Color {
        wrong ? RK.color.dangerText : focused ? RK.color.link : RK.color.lineControl
    }
}

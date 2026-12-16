import SwiftUI

/// A permission or a download: what it is for, where it stands, and what to do about it.
struct AccessRow<Actions: View>: View {
    let title: String
    let text: String
    let chip: StatusChip
    @ViewBuilder var actions: Actions

    var body: some View {
        VStack(alignment: .leading, spacing: RK.space.s8) {
            HStack(spacing: RK.space.s8) {
                Text(title).type(RK.type.ui, weight: .semibold).foregroundStyle(RK.color.ink)
                chip
            }
            Text(text).type(RK.type.label).foregroundStyle(RK.color.inkMuted).fixedSize(horizontal: false, vertical: true)
            actions
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

struct AccessibilityCard: View {
    let access: Access

    var body: some View {
        Card {
            AccessRow(
                title: Access.pane, text: "Lets ClickWing read and use the apps you allow, and see you press Escape to stop it.",
                chip: access.accessibility ? StatusChip(kind: .ready, text: "On") : StatusChip(kind: .attention, text: "Off")
            ) {
                if !access.accessibility {
                    HStack(spacing: RK.space.s8) {
                        Button("Ask macOS", action: access.askAccessibility).buttonStyle(.rkSecondary)
                        OpenPane(pane: .accessibility)
                    }
                }
            }
        }
    }
}

struct VoiceCard: View {
    let access: Access

    var body: some View {
        Card {
            AccessRow(
                title: "Microphone",
                text: "Lets you speak a request while you hold a key. It becomes text on this Mac, and no sound is kept or sent. macOS downloads Apple's speech model for this, once.",
                chip: microphone
            ) {
                switch access.microphone {
                case .notAsked:
                    Button("Allow microphone") { Task { await access.askMicrophone() } }.buttonStyle(.rkSecondary)
                case .denied: OpenPane(pane: .microphone)
                case .allowed: EmptyView()
                }
            }
            if access.microphone == .allowed, access.speech != .ready {
                Rectangle().fill(RK.color.line).frame(height: RK.component.borderWidth)
                AccessRow(title: "Speech model", text: speechText, chip: speech) {
                    switch access.speech {
                    case .missing, .failed:
                        Button("Download model") { Task { await access.fetchSpeech() } }.buttonStyle(.rkSecondary)
                    case .downloading(let done): ProgressBar(label: "Downloading the speech model", done: done)
                    case .unknown, .ready, .unsupported: EmptyView()
                    }
                }
            }
        }
        .task { await access.checkSpeech() }
    }

    private var microphone: StatusChip {
        switch access.microphone {
        case .notAsked: StatusChip(kind: .neutral, text: "Not asked")
        case .allowed: StatusChip(kind: .ready, text: "On")
        case .denied: StatusChip(kind: .attention, text: "Off")
        }
    }

    private var speech: StatusChip {
        switch access.speech {
        case .unknown: StatusChip(kind: .progress, text: "Checking")
        case .missing: StatusChip(kind: .neutral, text: "Not downloaded")
        case .downloading: StatusChip(kind: .progress, text: "Downloading")
        case .ready: StatusChip(kind: .ready, text: "Ready")
        case .unsupported: StatusChip(kind: .neutral, text: "Not available")
        case .failed: StatusChip(kind: .failed, text: "Failed")
        }
    }

    private var speechText: String {
        switch access.speech {
        case .unsupported(let why), .failed(let why): why
        default: "Apple's own, in your Mac's language. macOS downloads it from Apple, once."
        }
    }
}

/// Opens System Settings where a permission is.
struct OpenPane: View {
    enum Pane: String { case accessibility = "Privacy_Accessibility", microphone = "Privacy_Microphone" }

    let pane: Pane

    var body: some View {
        Button("Open System Settings") {
            if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?\(pane.rawValue)") {
                NSWorkspace.shared.open(url)
            }
        }
        .buttonStyle(.rkSecondary)
    }
}

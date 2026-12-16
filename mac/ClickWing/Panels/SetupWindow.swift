import SwiftUI

/// The spec's three steps (Onboarding), in order.
enum SetupStep: Int, CaseIterable {
    case allow, engine, practice

    var title: String {
        switch self {
        case .allow: "Let ClickWing use your apps"
        case .engine: "Choose your AI"
        case .practice: "Try it once"
        }
    }
}

/// Opens at launch until it was finished once, and from the menu.
@MainActor
final class SetupWindow: NSObject, NSWindowDelegate {
    private static let finished = "setupFinished"

    private let model: Model
    private var window: NSWindow?

    init(model: Model) { self.model = model }

    static var isDue: Bool { !UserDefaults.standard.bool(forKey: finished) }

    func show() {
        if window == nil {
            let view = SetupView(model: model) { [weak self] in self?.finish() }
            let window = NSWindow(contentViewController: NSHostingController(rootView: view))
            window.title = "Set up ClickWing"
            window.styleMask = [.titled, .closable, .miniaturizable]
            window.isReleasedWhenClosed = false
            window.delegate = self
            window.center()
            self.window = window
        }
        NSApp.activate()
        window?.makeKeyAndOrderFront(nil)
    }

    private func finish() {
        UserDefaults.standard.set(true, forKey: Self.finished)
        window?.close()
    }

    /// The next time it starts at the first step.
    func windowWillClose(_: Notification) {
        window = nil
        model.clear()
    }
}

struct SetupView: View {
    let model: Model
    @State var step = SetupStep.allow
    /// Every AI is listed, not only Claude Code.
    @State private var others = false
    var finish: () -> Void = {}

    var body: some View {
        VStack(alignment: .leading, spacing: RK.space.s16) {
            VStack(alignment: .leading, spacing: RK.space.s8) {
                Text("Step \(step.rawValue + 1) of \(SetupStep.allCases.count)").type(RK.type.label)
                    .foregroundStyle(RK.color.inkMuted)
                ProgressBar(label: "Setup", done: Double(step.rawValue + 1) / Double(SetupStep.allCases.count))
            }
            ScrollView {
                VStack(alignment: .leading, spacing: RK.space.s16) {
                    Text(step.title).type(RK.type.sectionHeading).foregroundStyle(RK.color.title)
                        .accessibilityAddTraits(.isHeader)
                    content
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                // Room for the focus ring and the shadow, which a scroll view cuts off.
                .padding(RK.space.s4)
            }
            .id(step) // each step starts at its top
            footer
        }
        .padding(RK.space.s24)
        .frame(width: Metrics.setupWidth, height: Metrics.setupHeight)
        .background(RK.color.bg)
        .task { await model.access.watch() }
        .task(id: "\(step) \(model.settings.engine)") { await model.checkEngine() }
    }

    private var footer: some View {
        HStack(spacing: RK.space.s8) {
            if step != .allow { Button("Back") { go(-1) }.buttonStyle(.rkGhost) }
            Spacer(minLength: 0)
            if step == .practice {
                Button("Start using ClickWing", action: finish).buttonStyle(BlockButtonStyle()).disabled(model.working)
            } else {
                Button("Continue") { go(1) }.buttonStyle(.rkPrimary).keyboardShortcut(.defaultAction)
                    .disabled(step == .allow && !model.access.accessibility)
            }
        }
    }

    private func go(_ by: Int) {
        if let next = SetupStep(rawValue: step.rawValue + by) { step = next }
    }

    @ViewBuilder private var content: some View {
        switch step {
        case .allow:
            Note("ClickWing asks you before it uses an app for the first time, and before it sends, deletes or pays for anything.")
            AccessibilityCard(access: model.access)
            if !model.access.accessibility {
                Note("Choose Ask macOS, then Open System Settings. Turn on ClickWing in the list and come back here.")
            }
            VoiceCard(access: model.access)
            Note("The microphone is only for speaking. Leave it off if you would rather type.")
        case .engine:
            if model.settings.engine == .claudeCode, !others {
                Note("It gets your request and the text of the apps ClickWing uses for it.")
                Card { EngineDetails(model: model, brief: true) }
                Button("Use another AI") { others = true }.buttonStyle(.rkSecondary)
            } else {
                EngineSection(model: model)
            }
        case .practice:
            practice
        }
    }

    @ViewBuilder private var practice: some View {
        TalkShortcutCard(model: model)
        Note("To stop ClickWing, press Escape twice.")
        if let why = model.cannotPractise {
            Callout(kind: .notice, title: "Not ready yet", text: why) {}
        } else {
            Card {
                Text(verbatim: "“\(Model.practiceRequest)”").type(RK.type.ui, weight: .semibold).foregroundStyle(RK.color.ink)
                Note("This is only practice: nothing is typed. When ClickWing asks to use TextEdit, choose This session. It then outlines where it would type.")
                if model.working {
                    Button("Stop") { model.stop(.panel) }.buttonStyle(.rkSecondary).disabled(model.stopping)
                } else {
                    Button(model.practised ? "Try again" : "Try it", action: model.practise).buttonStyle(.rkPrimary)
                }
            }
            if model.practised, !model.request.isEmpty { TurnBlock(model: model) }
        }
    }
}

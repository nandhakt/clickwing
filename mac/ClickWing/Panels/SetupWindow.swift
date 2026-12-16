import SwiftUI

/// The spec's six steps (Onboarding), in order.
enum SetupStep: Int, CaseIterable {
    case welcome, engine, accessibility, voice, shortcuts, practice

    var title: String {
        switch self {
        case .welcome: "ClickWing uses your apps for you"
        case .engine: "Choose the AI"
        case .accessibility: "Let ClickWing use your apps"
        case .voice: "Speak your requests"
        case .shortcuts: "Two shortcuts to know"
        case .practice: "Try it without risk"
        }
    }
}

/// Opens at launch until it was finished once, and from the menu.
@MainActor
final class SetupWindow: NSObject, NSWindowDelegate {
    private static let finished = "setupFinished"

    private let model: Model
    private let done: () -> Void
    private var window: NSWindow?

    init(model: Model, done: @escaping () -> Void) { (self.model, self.done) = (model, done) }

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
        done()
    }

    /// The next time it starts at the first step.
    func windowWillClose(_: Notification) {
        window = nil
        model.overlay.clearTargets()
    }
}

struct SetupView: View {
    let model: Model
    @State var step = SetupStep.welcome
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
            if step != .welcome { Button("Back") { go(-1) }.buttonStyle(.rkGhost) }
            Spacer(minLength: 0)
            if step == .engine { // the details are further down
                let state = model.engineStates[model.settings.engine]?.chip(model.settings.engine)
                Text(model.settings.engine.label).type(RK.type.label).foregroundStyle(RK.color.inkMuted)
                StatusChip(kind: state?.kind ?? .progress, text: state?.text ?? "Checking")
            }
            switch step {
            case .practice: Button("Start using ClickWing", action: finish).buttonStyle(BlockButtonStyle()).disabled(model.working)
            case .voice where model.access.microphone != .allowed:
                Button("Skip, I will type") { go(1) }.buttonStyle(.rkSecondary)
            default:
                Button("Continue") { go(1) }.buttonStyle(.rkPrimary).keyboardShortcut(.defaultAction)
                    .disabled(step == .accessibility && !model.access.accessibility)
            }
        }
    }

    private func go(_ by: Int) {
        if let next = SetupStep(rawValue: step.rawValue + by) { step = next }
    }

    @ViewBuilder private var content: some View {
        switch step {
        case .welcome:
            Note("Ask for something in your own words. ClickWing reads the app, plans the steps and does them, while you keep working.")
            Card {
                point("check-square", RK.color.iconGreen, RK.color.iconGreenFill, "Only apps you allow", "It asks before it reads an app for the first time. Password managers and password fields are always off limits.")
                point("shield-check", RK.color.iconRose, RK.color.iconRoseFill, "It asks before it matters", "Sending, deleting, paying and the like wait for your own click.")
                point("keyboard", RK.color.iconCyan, RK.color.iconCyanFill, "You can always stop it", "Press Escape twice.")
                point("lock-simple", RK.color.iconAmber, RK.color.iconAmberFill, "What leaves this Mac", "Your request and the text of the apps it uses go to the AI you choose next. With a local model nothing leaves.")
            }
        case .engine:
            EngineSection(model: model)
        case .accessibility:
            Note("macOS asks for your permission before any app may read or use another one. It calls this \(Access.pane).")
            AccessibilityCard(access: model.access)
            if !model.access.accessibility {
                Card {
                    Text("1. Choose Ask macOS, then Open System Settings in its message.\n2. Turn on ClickWing in the list, and confirm it.\n3. Come back here. It turns green by itself.\nmacOS shows its message only once. If none comes, choose Open System Settings here.")
                        .type(RK.type.label).foregroundStyle(RK.color.inkSecondary)
                }
            }
        case .voice:
            Note("This is only for speaking. Skip it if you would rather type; you can turn it on later in Settings, under Privacy.")
            VoiceCard(access: model.access)
        case .shortcuts:
            ShortcutsSection(model: model)
        case .practice:
            practice
        }
    }

    private func point(_ icon: String, _ line: Color, _ fill: Color, _ title: String, _ text: String) -> some View {
        HStack(alignment: .top, spacing: RK.space.s12) {
            DuotoneIcon(name: icon, line: line, fill: fill)
            VStack(alignment: .leading, spacing: 0) {
                Text(title).type(RK.type.ui, weight: .semibold).foregroundStyle(RK.color.ink)
                Note(text)
            }
        }
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private var practice: some View {
        Note("In Dry-run, ClickWing plans the steps and outlines what it would use, but does nothing. This opens TextEdit with an empty page and asks the AI once.")
        if let why = model.cannotPractise {
            Callout(kind: .notice, title: "Not ready yet", text: why) {}
        } else {
            Card {
                Text(verbatim: "“\(Model.practiceRequest)”").type(RK.type.ui, weight: .semibold).foregroundStyle(RK.color.ink)
                Note("ClickWing first asks whether it may use TextEdit. Choose This session. Then look for the outline in TextEdit, and move this window if it is in the way.")
                if model.working {
                    Button("Stop") { model.stop(.panel) }.buttonStyle(.rkSecondary).disabled(model.stopping)
                } else {
                    Button(model.practised ? "Try again" : "Try it", action: model.practise).buttonStyle(.rkPrimary)
                }
            }
            if model.practised { TurnBlock(model: model) }
        }
    }
}

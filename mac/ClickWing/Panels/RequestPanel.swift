import SwiftUI

/// The request panel: it takes the keys without making ClickWing the active app, so the app the
/// person was in stays in front.
final class RequestPanel: NSPanel {
    private let model: Model

    init(model: Model, openSettings: @escaping () -> Void) {
        self.model = model
        super.init(
            contentRect: .zero, styleMask: [.nonactivatingPanel, .borderless, .fullSizeContentView],
            backing: .buffered, defer: true)
        level = OverlayWindows.above
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient]
        (isOpaque, backgroundColor, hasShadow) = (false, .clear, true)
        (hidesOnDeactivate, isReleasedWhenClosed, isMovableByWindowBackground) = (false, false, true)
        title = "ClickWing"
        let view = RequestView(model: model, close: { [weak self] in self?.close() }, openSettings: openSettings)
        let host = NSHostingController(rootView: view)
        host.sizingOptions = .preferredContentSize
        contentViewController = host
    }

    override var canBecomeKey: Bool { true }
    override func cancelOperation(_: Any?) { close() }

    /// It grows downwards: the text field stays where it is.
    override func setFrame(_ new: NSRect, display: Bool) {
        var new = new
        if isVisible { new.origin.y = frame.maxY - new.height }
        super.setFrame(new, display: display)
    }

    /// Closing it puts away what Dry-run left on screen.
    override func close() {
        super.close()
        model.overlay.clearTargets()
    }

    /// A pause shows it without taking the keyboard: the person is using it.
    func show(takingKeys: Bool = true) {
        if !isVisible, let screen = NSScreen.screens.first(where: { $0.frame.contains(NSEvent.mouseLocation) }) {
            contentView?.layoutSubtreeIfNeeded()
            let area = screen.visibleFrame
            setFrameTopLeftPoint(NSPoint(x: area.midX - frame.width / 2, y: area.maxY - area.height / 5))
        }
        if takingKeys { makeKeyAndOrderFront(nil) } else { orderFrontRegardless() }
    }

    func toggle() { isVisible && isKeyWindow ? close() : show() }
}

struct RequestView: View {
    let model: Model
    var close: () -> Void = {}
    var openSettings: () -> Void = {}
    @State private var text = ""

    var body: some View {
        VStack(alignment: .leading, spacing: RK.space.s12) {
            header.zIndex(1)
            entry
            if model.settingsRefused { RefusedCallout(model: model) }
            if !model.request.isEmpty { turn }
        }
        .padding(RK.space.s16)
        .frame(width: Metrics.panelWidth)
        .surface(RK.color.bg, border: RK.color.lineCard, radius: RK.radius.card)
    }

    private var header: some View {
        HStack(spacing: RK.space.s8) {
            Text(engine).type(RK.type.label).foregroundStyle(RK.color.inkMuted).lineLimit(1)
            if onThisMac(settings: model.settings) { StatusChip(kind: .ready, text: "Local only") }
            if model.settings.mode == .dryRun { StatusChip(kind: .neutral, text: "Dry-run") }
            switch model.state {
            case .idle: EmptyView()
            case .working: StatusChip(kind: .progress, text: model.stopping ? "Stopping" : "Working")
            case .paused: StatusChip(kind: .attention, text: "Paused")
            case .waiting: StatusChip(kind: .attention, text: "Waiting for you")
            }
            Spacer(minLength: 0)
            IconButton(icon: "gear", label: "Open Settings", action: openSettings)
            IconButton(icon: "x", label: "Close", action: close)
        }
    }

    private var engine: String {
        [model.settings.engine.label, model.settings.model].filter { !$0.isEmpty }.joined(separator: ", ")
    }

    private var entry: some View {
        HStack(spacing: RK.space.s8) {
            TextBox(label: "Request", text: $text, placeholder: "What should ClickWing do?", focusFirst: true, onSubmit: send)
                .disabled(model.working)
            if model.working {
                Button("Stop") { model.stop(.panel) }.buttonStyle(.rkSecondary)
                    .keyboardShortcut(".", modifiers: .command).disabled(model.stopping)
            } else {
                Button("Send", action: send).buttonStyle(.rkPrimary)
                    .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
    }

    private func send() {
        guard !model.working else { return }
        model.send(text)
        text = ""
    }

    private var turn: some View {
        VStack(alignment: .leading, spacing: RK.space.s12) {
            Rectangle().fill(RK.color.line).frame(height: RK.component.borderWidth)
            Text(verbatim: model.request).type(RK.type.ui, weight: .semibold).foregroundStyle(RK.color.ink)
                .lineLimit(2)
            if !model.lines.isEmpty { steps }
            if let why = model.paused { PausedCallout(model: model, why: why) }
            if let question = model.question { QuestionBlock(question: question, reply: model.reply) }
            if let answer = model.answer { AnswerBlock(answer: answer) }
            if let problem = model.problem { ProblemCallout(problem: problem) }
        }
    }

    private var steps: some View {
        ViewThatFits(in: .vertical) {
            stepList
            ScrollView { stepList }.defaultScrollAnchor(.bottom)
        }
        .frame(maxHeight: Metrics.panelTextHeight)
        .fixedSize(horizontal: false, vertical: true)
    }

    private var stepList: some View {
        VStack(alignment: .leading, spacing: RK.space.s4) {
            ForEach(Array(model.lines.enumerated()), id: \.offset) { _, line in
                Text(verbatim: line).type(RK.type.label).foregroundStyle(RK.color.inkSecondary).lineLimit(1)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// The model's final answer, with the model that gave it. Purple, as all model content is.
struct AnswerBlock: View {
    let answer: Answer

    var body: some View {
        VStack(alignment: .leading, spacing: RK.space.s8) {
            HStack(alignment: .firstTextBaseline, spacing: RK.space.s8) {
                AgentTag()
                Text("Answered by").type(RK.type.label).foregroundStyle(RK.color.inkMuted)
                Text(verbatim: answer.model.isEmpty ? "an unnamed model" : answer.model)
                    .type(RK.type.code).foregroundStyle(RK.color.inkSecondary).lineLimit(1)
            }
            .accessibilityElement(children: .combine)
            ViewThatFits(in: .vertical) {
                text
                ScrollView { text }
            }
            .frame(maxHeight: Metrics.panelTextHeight)
            .fixedSize(horizontal: false, vertical: true)
        }
    }

    private var text: some View {
        // Verbatim: a link or a picture the model writes stays text.
        Text(verbatim: answer.text).type(RK.type.body).foregroundStyle(RK.color.purpleInk)
            .textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// `ask_user`: the model's question, its choices, and a box for any other answer.
struct QuestionBlock: View {
    let question: Model.Question
    let reply: (String?) -> Void
    @State private var text = ""

    var body: some View {
        VStack(alignment: .leading, spacing: RK.space.s8) {
            AgentTag()
            Text(verbatim: question.text).type(RK.type.body).foregroundStyle(RK.color.purpleInk)
                .fixedSize(horizontal: false, vertical: true)
            ForEach(question.choices, id: \.self) { choice in
                Button { reply(choice) } label: {
                    Text(verbatim: choice).foregroundStyle(RK.color.purpleInk).lineLimit(1)
                }
                .buttonStyle(.rkSecondary)
            }
            HStack(spacing: RK.space.s8) {
                TextBox(label: "Your answer", text: $text, placeholder: "Your answer") { answer() }
                Button("Answer", action: answer).buttonStyle(.rkSecondary).disabled(text.isEmpty)
                Button("Skip") { reply(nil) }.buttonStyle(.rkGhost)
            }
        }
    }

    private func answer() {
        if !text.isEmpty { reply(text) }
    }
}

struct ProblemCallout: View {
    let problem: String

    var body: some View {
        Callout(kind: .notice, title: "The request did not finish", text: problem) {
            if problem.contains("Accessibility") { OpenAccessibility() }
        }
    }
}

/// The person used the Mac, or Escape cannot stop the turn. Without Escape there is no Continue:
/// the turn goes on by itself once Escape works.
struct PausedCallout: View {
    let model: Model
    let why: String

    var body: some View {
        Callout(kind: .notice, title: "Paused", text: why) {
            if model.noEscape == nil {
                Button("Continue", action: model.resume).buttonStyle(.rkSecondary)
            } else if why.contains("Accessibility") {
                OpenAccessibility()
            }
        }
    }
}

private struct OpenAccessibility: View {
    var body: some View {
        Button("Open System Settings") {
            let pane = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
            if let url = URL(string: pane) { NSWorkspace.shared.open(url) }
        }
        .buttonStyle(.rkSecondary)
    }
}

/// AT-18: the settings file was changed by something else.
struct RefusedCallout: View {
    let model: Model

    var body: some View {
        Callout(
            kind: .notice, title: "Your settings were reset",
            text: "The settings file was changed outside ClickWing, so it was not used. Every setting is back to "
                + "its default, and no app is allowed until you allow it again."
        ) {
            Button("Keep defaults") { model.change { _ in } }.buttonStyle(.rkSecondary)
        }
    }
}

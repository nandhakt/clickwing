import AppKit
import Observation

/// What the panel, the menu and the Settings window show. Held in memory only.
@MainActor @Observable
final class Model {
    enum State { case idle, working, paused, waiting }

    /// `ask_user`: written by the model, so it is drawn as model content.
    struct Question {
        let text: String
        let choices: [String]
        let reply: Reply<String?>
    }

    @ObservationIgnored let core: any CoreProtocol
    let overlay: Overlay
    private(set) var settings: AppSettings
    private(set) var settingsRefused: Bool
    /// Why the last change was not saved.
    private(set) var saveProblem: String?
    var shortcutTaken = false
    private(set) var engineStates: [EngineId: EngineState] = [:]

    private(set) var working = false
    private(set) var stopping = false
    private(set) var request = ""
    private(set) var lines: [String] = []
    private(set) var answer: Answer?
    /// Why there is no answer, in ClickWing's words.
    private(set) var problem: String?
    private(set) var question: Question?
    /// The trusted panel's question: consent, bringing an app forward, or a confirmation.
    private(set) var asking: Asking?
    /// Why the next step waits, in ClickWing's words.
    private(set) var pausedBecause: String?
    /// Why Escape cannot stop the turn. The next step waits for this too.
    private(set) var noEscape: String?
    /// Set while a turn runs, if no other app has the stop shortcut.
    var stopShortcutWorks = false

    @ObservationIgnored private var held: Reply<Bool>?

    @ObservationIgnored var needsPerson: () -> Void = {}
    /// A turn begins, before its first step, or has ended.
    @ObservationIgnored var turnChanged: () -> Void = {}
    @ObservationIgnored var gotPaused: (String) -> Void = { _ in }
    /// `asking` is there, or gone.
    @ObservationIgnored var askingChanged: () -> Void = {}
    @ObservationIgnored var shortcutChanged: () -> Void = {}

    init(core: any CoreProtocol, overlay: Overlay = Overlay()) {
        (self.core, self.overlay) = (core, overlay)
        settings = core.settings()
        settingsRefused = core.settingsRefused()
    }

    var state: State { question != nil || asking != nil ? .waiting : paused != nil ? .paused : working ? .working : .idle }

    // MARK: Settings

    /// Every change is signed and saved at once. One that cannot be saved is not used.
    func change(_ edit: (inout AppSettings) -> Void) {
        var new = settings
        edit(&new)
        guard new != settings || settingsRefused else { return }
        do {
            try core.saveSettings(settings: new)
            let shortcut = new.shortcut != settings.shortcut
            (settings, settingsRefused, saveProblem) = (new, false, nil)
            if shortcut { shortcutChanged() }
        } catch {
            saveProblem = error.reason
        }
    }

    /// Asks the engine in use whether it can run. Slow, so away from the main thread.
    func checkEngine() async {
        let (engine, core) = (settings.engine, core)
        engineStates[engine] = nil
        let state = await Task.detached { core.engineState(engine: engine) }.value
        engineStates[engine] = state
    }

    func saveKey(_ key: String, for engine: EngineId) -> String? {
        do {
            try core.storeKey(engine: engine, key: key)
            return nil
        } catch {
            return error.reason
        }
    }

    // MARK: One request

    func send(_ text: String) {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, !working else { return }
        (request, lines, answer, problem) = (text, [], nil, nil)
        working = true
        overlay.begin()
        turnChanged()
        let core = core
        Task {
            let result = await Task.detached(priority: .userInitiated) {
                Result { try core.runTurn(text: text) }
            }.value
            reply(nil)
            decide(.no)
            (working, stopping, pausedBecause, noEscape) = (false, false, nil, nil)
            release()
            overlay.end()
            turnChanged()
            switch result {
            case .success(let end) where end.isError: problem = end.text
            case .success(let end): answer = end
            case .failure(let error): problem = error.reason
            }
        }
    }

    func stop(_ route: StopRoute) {
        guard working else { return }
        stopping = true
        core.stop(by: route.rawValue)
        if asking != nil { logAnswer(.no, from: .stop, .answered) }
        overlay.clearModel()
        reply(nil)
        decide(.no)
        release()
    }

    // MARK: Paused

    var paused: String? { working && !stopping ? noEscape ?? pausedBecause : nil }

    /// The person used the Mac themselves: the next step waits until they press Continue.
    func pause(_ why: String) {
        guard working, !stopping else { return }
        pausedBecause = why
        pauseChanged()
        gotPaused(why)
    }

    func escapeIsGone(because why: String) {
        guard working, !stopping, noEscape != why else { return }
        noEscape = why
        pauseChanged()
        gotPaused(why)
    }

    func escapeIsBack() {
        guard noEscape != nil else { return }
        noEscape = nil
        pauseChanged()
    }

    func resume() {
        pausedBecause = nil
        pauseChanged()
    }

    /// Before every step. The answer is whether it had to wait, and comes when it no longer has to.
    func hold(_ reply: Reply<Bool>) {
        if paused == nil { reply.give(false) } else { held = reply }
    }

    private func pauseChanged() {
        overlay.pill = noEscape != nil ? .noEscape : paused != nil ? .paused : .working
        if paused == nil { release() }
    }

    private func release() {
        held?.give(true)
        held = nil
    }

    func progress(_ line: String) {
        if lines.last != line { lines.append(line) }
    }

    func draw(clear: Bool, _ shapes: [Shape]) {
        guard working, !stopping else { return }
        if clear { overlay.clearModel() }
        overlay.add(shapes)
    }

    func ask(_ question: Question) {
        guard working, !stopping else { return question.reply.give(nil) }
        self.question = question
        needsPerson()
    }

    /// Opens the trusted panel. The turn waits for `decide`.
    func put(_ asking: Asking) {
        guard working, !stopping else { return asking.reply.give(.no) }
        self.asking = asking
        if case .confirm(let about) = asking.what, let window = about.window, let target = about.target {
            overlay.ask(target.rect, in: window)
        }
        askingChanged()
    }

    func decide(_ decision: Asking.Decision) {
        guard let asking else { return }
        self.asking = nil
        overlay.ask(nil)
        askingChanged()
        asking.reply.give(decision)
    }

    /// Who answered the trusted panel, or tried to. One line in the action log.
    func logAnswer(_ decision: Asking.Decision, from source: Asking.Source, _ outcome: Asking.Outcome) {
        guard let what = asking?.what else { return }
        let (name, pid): (String, pid_t?) = switch source {
        case .hardware: ("hardware", 0)
        case .process(let pid): ("process", pid)
        case .accessibility: ("accessibility", nil)
        case .timer: ("timer", nil)
        case .stop: ("stop", nil)
        }
        let app = pid.flatMap { $0 > 0 ? Identity.bundleId(of: $0) : nil }
        core.logAnswer(
            panel: what.name, button: what.button(decision), source: name, pid: pid, bundleId: app,
            outcome: outcome.rawValue)
    }

    /// Adds an app to the allowed ones. False if that could not be saved.
    func allow(_ app: AppEntry) -> Bool {
        change { if !$0.allowed.contains(app) { $0.allowed.append(app) } }
        return settings.allowed.contains(app)
    }

    /// Answers the open question; nil dismisses it.
    func reply(_ text: String?) {
        question?.reply.give(text)
        question = nil
    }
}

/// What the trusted panel asks. ClickWing's own words, but for the reason in a confirmation.
struct Asking {
    enum What {
        case consent(app: String, bundleId: String)
        case forward(app: String)
        case confirm(Confirmation)

        /// For the action log.
        var name: String {
            switch self {
            case .consent: "consent"
            case .forward: "forward"
            case .confirm: "confirm"
            }
        }

        func button(_ decision: Decision) -> String {
            switch (self, decision) {
            case (.confirm, .no): "cancel"
            case (_, .no): "not_now"
            case (_, .always): "always"
            case (.consent, .once): "this_session"
            case (.forward, .once): "allow"
            case (.confirm, .once): "do_it"
            }
        }
    }

    enum Decision { case no, once, always }
    enum Source { case hardware, process(pid_t?), accessibility, timer, stop }
    enum Outcome: String { case answered, refused, tooSoon = "too_soon" }

    let what: What
    let reply: Reply<Decision>
}

/// One answer, from the main thread to the turn's thread, which waits for it.
final class Reply<Answer: Sendable>: @unchecked Sendable {
    private let given = DispatchSemaphore(value: 0)
    private var answer: Answer?

    func give(_ answer: Answer) {
        self.answer = answer
        given.signal()
    }

    func wait() -> Answer {
        given.wait()
        return answer!
    }
}

extension EngineId {
    static let hosted: [EngineId] = [.claudeCode, .anthropic, .openAi, .openRouter, .compatible]
    static let local: [EngineId] = [.ollama, .lmStudio]

    var label: String {
        switch self {
        case .claudeCode: "Claude Code"
        case .anthropic: "Anthropic"
        case .openAi: "OpenAI"
        case .openRouter: "OpenRouter"
        case .compatible: "Another server"
        case .ollama: "Ollama"
        case .lmStudio: "LM Studio"
        }
    }

    var usesKey: Bool { [.anthropic, .openAi, .openRouter, .compatible].contains(self) }
}

extension AppSettings {
    var shortcut: Shortcut {
        get { Shortcut(key: panelKey, modifiers: panelModifiers) }
        set { (panelKey, panelModifiers) = (newValue.key, newValue.modifiers) }
    }

    /// The model asked for. The panel names the one that answered.
    var model: String {
        let mine = models[engineName(engine: engine)] ?? ""
        return mine.isEmpty ? defaultModel(engine: engine) : mine
    }
}

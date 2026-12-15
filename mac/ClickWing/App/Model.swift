import AppKit
import Observation

/// What the panel, the menu and the Settings window show. Held in memory only.
@MainActor @Observable
final class Model {
    enum State { case idle, working, waiting }

    /// `ask_user`: written by the model, so it is drawn as model content.
    struct Question {
        let text: String
        let choices: [String]
        let reply: Reply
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

    @ObservationIgnored var needsPerson: () -> Void = {}
    @ObservationIgnored var shortcutChanged: () -> Void = {}

    init(core: any CoreProtocol, overlay: Overlay = Overlay()) {
        (self.core, self.overlay) = (core, overlay)
        settings = core.settings()
        settingsRefused = core.settingsRefused()
    }

    var state: State { question != nil ? .waiting : working ? .working : .idle }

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
        let core = core
        Task {
            let result = await Task.detached(priority: .userInitiated) {
                Result { try core.runTurn(text: text) }
            }.value
            reply(nil)
            (working, stopping) = (false, false)
            overlay.end()
            switch result {
            case .success(let end) where end.isError: problem = end.text
            case .success(let end): answer = end
            case .failure(let error): problem = error.reason
            }
        }
    }

    func stop() {
        guard working else { return }
        stopping = true
        core.stop()
        overlay.clearModel()
        reply(nil)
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

    /// Answers the open question; nil dismisses it.
    func reply(_ text: String?) {
        question?.reply.give(text)
        question = nil
    }
}

/// One answer, from the main thread to the turn's thread, which waits for it.
final class Reply: @unchecked Sendable {
    private let given = DispatchSemaphore(value: 0)
    private var answer: String?

    func give(_ answer: String?) {
        self.answer = answer
        given.signal()
    }

    func wait() -> String? {
        given.wait()
        return answer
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

import AppKit
import Observation

/// What the panel, the menu and the Settings window show. Held in memory only.
@MainActor @Observable
final class Model {
    enum State { case idle, listening, working, paused, waiting }

    /// `ask_user`: written by the model, so it is drawn as model content.
    struct Question {
        let text: String
        let choices: [String]
        let reply: Reply<String?>
    }

    @ObservationIgnored let core: any CoreProtocol
    let overlay: Overlay
    let access: Access
    private(set) var settings: AppSettings
    private(set) var settingsRefused: Bool
    /// Why the last change was not saved.
    private(set) var saveProblem: String?
    var shortcutTaken = false
    var talkTaken = false
    /// A new shortcut is being chosen: the old ones are off, so that they can be pressed.
    var choosingShortcut = false { didSet { if choosingShortcut != oldValue { shortcutChanged() } } }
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

    /// Push-to-talk is on, from the press until the request is sent.
    private(set) var listening = false
    /// The microphone is open. It takes a moment after the keys go down.
    var microphoneOpen = false
    /// Why nothing that was said was sent, in ClickWing's words.
    private(set) var notHeard: String?

    /// The person opened the box to type in.
    var typing = false
    /// How the last turn ended. There for a moment.
    private var ended: Sign?
    @ObservationIgnored private var fading: Task<Void, Never>?

    @ObservationIgnored private var held: Reply<Bool>?

    @ObservationIgnored var openPractice: () -> Void = {}
    /// The panel has something for the person. With true it takes the keyboard.
    @ObservationIgnored var needsPerson: (Bool) -> Void = { _ in }
    /// A turn begins, before its first step, or has ended.
    @ObservationIgnored var turnChanged: () -> Void = {}
    @ObservationIgnored var gotPaused: (String) -> Void = { _ in }
    /// `asking` is there, or gone.
    @ObservationIgnored var askingChanged: () -> Void = {}
    @ObservationIgnored var shortcutChanged: () -> Void = {}

    /// The app passes the real `Access`. A test has the permission unless it says otherwise.
    init(core: any CoreProtocol, overlay: Overlay = Overlay(), access: Access = Access(accessibility: true)) {
        (self.core, self.overlay, self.access) = (core, overlay, access)
        settings = core.settings()
        settingsRefused = core.settingsRefused()
    }

    var state: State { listening ? .listening : question != nil || asking != nil ? .waiting : paused != nil ? .paused : working ? .working : .idle }

    // MARK: What is on screen

    /// What the floating logo says.
    struct Sign: Equatable {
        let word: String
        var line: String?
    }

    /// Nil when the logo is not there.
    var sign: Sign? {
        if listening {
            return microphoneOpen ? Sign(word: "Listening", line: working ? "Say “stop” to end the request." : nil) : Sign(word: "One moment")
        }
        if let notHeard, access.cannotListen == nil { return Sign(word: "Nothing sent", line: notHeard) }
        guard working else { return ended }
        let word = switch state {
        case _ where stopping: "Stopping"
        case .waiting: "Waiting for you"
        case .paused: "Paused"
        default: ["Working", overlay.app].compactMap(\.self).joined(separator: " in ")
        }
        return Sign(word: word, line: "“\(request)”")
    }

    /// There is something to read or to decide, so the panel is there too.
    var hasCard: Bool {
        question != nil || paused != nil || problem != nil || notHeard != nil && access.cannotListen != nil
            || answer.map { !$0.fast && !$0.text.isEmpty } ?? false
    }

    /// The logo goes after a moment.
    private func fade(after time: Duration = Metrics.signTime) {
        fading?.cancel()
        fading = Task {
            try? await Task.sleep(for: time)
            if !Task.isCancelled { tidy() }
        }
    }

    /// Puts away a turn that is over, unless its card is still there to be read.
    private func tidy() {
        fading?.cancel()
        ended = nil
        if access.cannotListen == nil { notHeard = nil }
        if !hasCard { clear() }
    }

    /// The card was closed.
    func clear() {
        notHeard = nil
        guard !working else { return }
        (request, lines, answer, problem) = ("", [], nil, nil)
        overlay.clearTargets()
    }

    // MARK: Settings

    /// Every change is signed and saved at once. One that cannot be saved is not used.
    func change(_ edit: (inout AppSettings) -> Void) {
        var new = settings
        edit(&new)
        guard new != settings || settingsRefused else { return }
        do {
            try core.saveSettings(settings: new)
            let shortcut = new.shortcut != settings.shortcut || new.talk != settings.talk
            (settings, settingsRefused, saveProblem) = (new, false, nil)
            if shortcut { shortcutChanged() }
        } catch {
            saveProblem = error.reason
        }
    }

    /// Asks the engine in use whether it can run. Slow, so away from the main thread. What was
    /// known stands until the answer comes.
    func checkEngine() async {
        let (engine, core) = (settings.engine, core)
        let state = await Task.detached { core.engineState(engine: engine) }.value
        engineStates[engine] = state
    }

    /// Shows "Checking" until the next answer.
    func forgetEngine() { engineStates[settings.engine] = nil }

    func saveKey(_ key: String, for engine: EngineId) -> String? {
        do {
            try core.storeKey(engine: engine, key: key)
            return nil
        } catch {
            return error.reason
        }
    }

    // MARK: One request

    /// A request is about to come: the core reads the front app's window now, so that a command
    /// that needs no model need not wait for it.
    func readAhead() {
        guard !working, access.accessibility else { return }
        Task.detached(priority: .userInitiated) { [core] in core.readAhead() }
    }

    func send(_ text: String) {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, !working else { return }
        fading?.cancel()
        (request, lines, answer, problem, practised, notHeard) = (text, [], nil, nil, false, nil)
        (typing, ended) = (false, nil)
        access.refresh()
        guard access.accessibility else {
            problem = "ClickWing may not use other apps yet. Turn it on in System Settings, under Privacy & Security, "
                + "\(Access.pane)."
            needsPerson(false)
            return
        }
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
            switch result {
            case _ where stopping: ended = Sign(word: "Stopped")
            case .success(let end) where end.isError: problem = end.text
            case .success(let end):
                answer = end
                ended = Sign(word: "Done", line: end.fast ? lines.last ?? end.text : nil)
            case .failure(let error): problem = error.reason
            }
            (working, stopping, pausedBecause, noEscape) = (false, false, nil, nil)
            release()
            overlay.end()
            turnChanged()
            // Setup shows its practice run itself.
            if hasCard, modeAfterPractice == nil { needsPerson(false) }
            fade()
            if let usual = modeAfterPractice { change { $0.mode = usual } }
            modeAfterPractice = nil
        }
    }

    // MARK: Push-to-talk

    func listen(_ on: Bool) {
        if on {
            notHeard = nil
            tidy()
        }
        (listening, microphoneOpen) = (on, false)
    }

    func didNotHear(_ why: String) {
        notHeard = why
        if access.cannotListen == nil { fade(after: Metrics.signTimeToRead) } else { needsPerson(false) }
    }

    // MARK: Setup's practice run

    static let practiceRequest = "Type hello in TextEdit"
    /// The turn shown is the practice run.
    private(set) var practised = false
    @ObservationIgnored private var modeAfterPractice: Mode?

    /// Why the practice run cannot start.
    var cannotPractise: String? {
        if !access.accessibility { return "Turn on \(Access.pane) first: go back to \(SetupStep.allow.title)." }
        return switch engineStates[settings.engine] {
        case .ready: nil
        case nil: "Checking \(settings.engine.label)."
        default: "\(settings.engine.label) cannot answer yet. Go back to \(SetupStep.engine.title) to see what it needs."
        }
    }

    /// Setup's last step: one request in Dry-run, whatever the mode is, on an empty page in TextEdit.
    func practise() {
        guard !working, cannotPractise == nil else { return }
        openPractice()
        modeAfterPractice = settings.mode
        change { $0.mode = .dryRun }
        send(Self.practiceRequest)
        practised = true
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
        needsPerson(true)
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

    var talk: Shortcut {
        get { Shortcut(key: talkKey, modifiers: talkModifiers) }
        set { (talkKey, talkModifiers) = (newValue.key, newValue.modifiers) }
    }

    /// The model asked for. The panel names the one that answered.
    var model: String {
        let mine = models[engineName(engine: engine)] ?? ""
        return mine.isEmpty ? defaultModel(engine: engine) : mine
    }
}

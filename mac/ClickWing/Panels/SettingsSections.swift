import Carbon.HIToolbox
import ServiceManagement
import SwiftUI
import UniformTypeIdentifiers

/// A paragraph that explains a section.
struct Note: View {
    let text: String
    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text).type(RK.type.label).foregroundStyle(RK.color.inkMuted).fixedSize(horizontal: false, vertical: true)
    }
}

/// A field that saves when the person presses Return, or leaves it.
private struct SettingField: View {
    let label: String
    let value: String
    var placeholder = ""
    var help: String?
    let save: (String) -> Void
    @State private var draft = ""
    @FocusState private var focused: Bool

    var body: some View {
        FormField(label: label, text: $draft, placeholder: placeholder, help: help, code: true, onSubmit: commit)
            .focused($focused)
            .onChange(of: focused) { if !focused { commit() } }
            .onChange(of: value, initial: true) { draft = value }
            .onDisappear(perform: commit)
    }

    private func commit() {
        if draft != value { save(draft.trimmingCharacters(in: .whitespaces)) }
    }
}

struct EngineSection: View {
    let model: Model

    var body: some View {
        let settings = model.settings
        Note("The engine is the AI that plans each step. It sees the text of the apps you allow.")
        Card {
            ForEach(EngineId.hosted, id: \.self, content: choice)
        }
        Card {
            SwitchRow(
                label: "Local models",
                description: "Run on this Mac, so nothing leaves it. Results depend on the model and the Mac.",
                chip: StatusChip(kind: .attention, text: "Experimental"),
                on: Binding(get: { settings.localModels }, set: { setLocal($0) }))
            if settings.localModels {
                ForEach(EngineId.local, id: \.self, content: choice)
                Note("A 9B model with a 32K context needs a Mac with more than 16 GB of memory.")
            }
        }
        Card { EngineDetails(model: model).id(settings.engine) }
    }

    private func choice(_ engine: EngineId) -> some View {
        Radio(label: engine.label, description: engine.about, selected: model.settings.engine == engine) {
            model.change { $0.engine = engine }
        }
    }

    private func setLocal(_ on: Bool) {
        model.change {
            $0.localModels = on
            if !on, EngineId.local.contains($0.engine) { $0.engine = .claudeCode }
        }
    }
}

extension EngineId {
    /// Who gets the request.
    var provider: String {
        switch self {
        case .claudeCode: "Anthropic, through Claude Code"
        case .compatible: "the server you set"
        default: label
        }
    }

    var about: String {
        switch self {
        case .claudeCode: "Your own Claude Code, on your Claude plan"
        case .anthropic: "Claude, with an API key"
        case .openAi: "With an API key"
        case .openRouter: "Many models, with one API key"
        case .compatible: "Any server that speaks the OpenAI API"
        case .ollama: "ClickWing sets its context length itself"
        case .lmStudio: "Load the model with its context length first"
        }
    }
}

struct EngineDetails: View {
    let model: Model
    /// Only whether it is ready, and what to do if not.
    var brief = false
    @State private var key = ""
    @State private var hasKey = false
    @State private var keyProblem: String?

    var body: some View {
        let (settings, engine) = (model.settings, model.settings.engine)
        HStack(spacing: RK.space.s8) {
            Text(engine.label).type(RK.type.ui, weight: .semibold).foregroundStyle(RK.color.ink)
            if let chip = model.engineStates[engine]?.chip(engine) {
                StatusChip(kind: chip.kind, text: chip.text)
            } else {
                StatusChip(kind: .progress, text: "Checking")
            }
            Spacer(minLength: 0)
            Button("Check again", action: check).buttonStyle(.rkGhost)
        }
        .onAppear { hasKey = engine.usesKey && model.core.hasKey(engine: engine) }
        if let help { Note(help) }
        if !brief { fields(settings, engine) }
    }

    @ViewBuilder private func fields(_ settings: AppSettings, _ engine: EngineId) -> some View {
        if engine == .compatible {
            SettingField(
                label: "Server address", value: settings.compatibleUrl, placeholder: "https://example.com/v1",
                help: "It must start with https://, or be on this Mac."
            ) { url in
                model.change { $0.compatibleUrl = url }
                check()
            }
        }
        SettingField(
            label: "Model", value: settings.models[engineName(engine: engine)] ?? "",
            placeholder: placeholder, help: "As the engine names it. The panel shows the model that answered."
        ) { name in
            model.change { $0.models[engineName(engine: engine)] = name.isEmpty ? nil : name }
            check()
        }
        if engine.usesKey { keyField(engine) }
        if EngineId.local.contains(engine) {
            SwitchRow(
                label: "Let it think first", description: "Slower: a request has 120 seconds in all.",
                on: Binding(get: { settings.localThink }, set: { on in model.change { $0.localThink = on } }))
        }
        if engine == .ollama {
            SettingField(
                label: "Context length", value: String(settings.ollamaContext),
                help: "In tokens. 32768 is the default, and ClickWing needs 24576 or more. More takes more memory."
            ) { text in
                if let tokens = UInt32(text) { model.change { $0.ollamaContext = tokens } }
                check()
            }
        }
    }

    private var placeholder: String {
        let usual = defaultModel(engine: model.settings.engine)
        return usual.isEmpty ? "Name of the model" : usual
    }

    private var help: String? {
        let engine = model.settings.engine
        return switch model.engineStates[engine] {
        case .failed(let reason): reason
        case .notInstalled where engine == .claudeCode: "Install Claude Code, then check again."
        case .notInstalled: "Its server is not running. Start it, then check again."
        case .notSignedIn where engine == .claudeCode: "Run claude in Terminal and sign in. ClickWing never sees the login."
        case .notSignedIn: "Add an API key below."
        case .ready, nil: nil
        }
    }

    private func check() {
        model.forgetEngine()
        Task { await model.checkEngine() }
    }

    @ViewBuilder private func keyField(_ engine: EngineId) -> some View {
        if hasKey {
            HStack(alignment: .center, spacing: RK.space.s12) {
                VStack(alignment: .leading, spacing: 0) {
                    Text("API key").type(RK.component.fieldLabel).foregroundStyle(RK.color.ink)
                    Text(verbatim: "••••••••••••").type(RK.type.code).foregroundStyle(RK.color.inkSecondary)
                        .accessibilityLabel("Saved in your Keychain")
                }
                Spacer(minLength: 0)
                Button("Remove key") { save("", for: engine) }.buttonStyle(.rkSecondary)
                    .accessibilityHint("Deletes it from your Keychain")
            }
        } else {
            HStack(alignment: .bottom, spacing: RK.space.s8) {
                FormField(
                    label: "API key", text: $key, placeholder: "Paste it here", error: keyProblem, code: true,
                    masked: true
                ) { save(key, for: engine) }
                Button("Save key") { save(key, for: engine) }.buttonStyle(.rkSecondary).disabled(key.isEmpty)
                    .padding(.bottom, keyProblem == nil ? RK.space.s4 : RK.space.s24)
            }
            Note("Kept in your Keychain and sent only to its own provider.")
        }
    }

    private func save(_ key: String, for engine: EngineId) {
        keyProblem = model.saveKey(key, for: engine)
        self.key = ""
        hasKey = model.core.hasKey(engine: engine)
        check()
    }
}

struct ShortcutsSection: View {
    let model: Model
    @State private var atLogin = SMAppService.mainApp.status == .enabled
    @State private var loginProblem: String?

    var body: some View {
        Note("Keep these, or choose ones that you don't use for anything else.")
        ShortcutCard(
            model: model, title: "Open the request panel", help: "Works in every app.", shortcut: model.settings.shortcut,
            usual: defaultSettings().shortcut, other: (model.settings.talk, "It already is your shortcut for speaking."), isTaken: model.shortcutTaken
        ) { new in model.change { $0.shortcut = new } }
        TalkShortcutCard(model: model)
        Card {
            HStack(spacing: RK.space.s12) {
                VStack(alignment: .leading, spacing: 0) {
                    Text("Stop ClickWing").type(RK.type.ui).foregroundStyle(RK.color.ink)
                    Text("Press Escape twice, or these keys. They cannot be changed.")
                        .type(RK.component.helpText).foregroundStyle(RK.color.inkMuted)
                }
                Spacer(minLength: 0)
                Text(Shortcut.stop.label).type(RK.type.code).foregroundStyle(RK.color.inkSecondary)
                    .accessibilityLabel("Control Option Escape")
            }
        }
        Card {
            SwitchRow(
                label: "Open ClickWing at login", description: "It stays in the menu bar and waits.",
                on: Binding(get: { atLogin }, set: { setLogin($0) }))
            if let loginProblem { Note(loginProblem) }
        }
    }

    private func setLogin(_ on: Bool) {
        do {
            if on { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
            loginProblem = nil
        } catch {
            loginProblem = error.localizedDescription
        }
        atLogin = SMAppService.mainApp.status == .enabled
    }
}

/// In Settings and in setup.
struct TalkShortcutCard: View {
    let model: Model

    var body: some View {
        ShortcutCard(
            model: model, title: "Hold to speak", help: "Let go to send. Press Escape to discard.", shortcut: model.settings.talk,
            usual: defaultSettings().talk, other: (model.settings.shortcut, "It already opens the request panel."), isTaken: model.talkTaken, canBeAlone: true
        ) { new in model.change { $0.talk = new } }
    }
}

/// A shortcut with its Change button, which takes the next key combination, and what is wrong with it.
struct ShortcutCard: View {
    let model: Model
    let title: String
    let help: String
    let shortcut: Shortcut
    /// The default. One press brings it back.
    let usual: Shortcut
    /// ClickWing's other one, and why it cannot be chosen here.
    let other: (shortcut: Shortcut, why: String)
    let isTaken: Bool
    /// One modifier key on the right will do.
    var canBeAlone = false
    /// Another only in a test.
    var onThisMac: [Shortcut]?
    let save: (Shortcut) -> Void
    @State private var listener: Any?
    @State private var refused: String?

    var body: some View {
        Card {
            HStack(spacing: RK.space.s12) {
                VStack(alignment: .leading, spacing: 0) {
                    Text(title).type(RK.type.ui).foregroundStyle(RK.color.ink)
                    Text(listener == nil ? help : prompt).type(RK.component.helpText).foregroundStyle(RK.color.inkMuted)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 0)
                if listener == nil {
                    Text(shortcut.label).type(RK.type.code).foregroundStyle(RK.color.inkSecondary)
                        .accessibilityLabel("Shortcut, \(shortcut.label)")
                }
                Button(listener == nil ? "Change" : "Cancel") { listener == nil ? listen() : stop() }
                    .buttonStyle(.rkSecondary)
                    .accessibilityLabel(listener == nil ? "Change the shortcut: \(title)" : "Keep the old shortcut")
            }
            if let refused {
                Callout(kind: .notice, title: "Choose another one", text: refused)
            } else if isTaken {
                Callout(kind: .notice, title: "Another app uses that shortcut", text: "Choose a different one here.")
            } else if let clash = SystemShortcuts.clash(with: shortcut, on: onThisMac ?? SystemShortcuts.enabled()) {
                Callout(kind: .notice, title: "macOS uses \(shortcut.label) too", text: Self.why(clash))
            }
            if shortcut != usual, usual != other.shortcut {
                Button("Use \(usual.label)") { choose(usual) }.buttonStyle(.rkSecondary)
            }
        }
        .onDisappear(perform: stop)
    }

    private var prompt: String {
        canBeAlone
            ? "Press and let go of the Option key to the right of the space bar, or press other keys." : "Press the new keys. Escape keeps the old ones."
    }

    static func why(_ clash: SystemShortcuts.Clash) -> String {
        let what = clash.name.map { "It is the shortcut for “\($0)”" } ?? "It is one of macOS's own shortcuts"
        let off = ". That one is off on this Mac now, but can come on when you add a keyboard language"
        return what + (clash.isOn ? "" : off)
            + ". Choose another one here, or change macOS's in System Settings, under Keyboard, Keyboard Shortcuts."
    }

    private func listen() {
        refused = nil
        model.choosingShortcut = true
        var choice = ShortcutChoice(canBeAlone: canBeAlone)
        listener = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .flagsChanged]) { event in
            switch choice.hear(event) {
            case .nothing: break
            case .cancelled: stop()
            case .chosen(let new): choose(new)
            case .onTheLeft: refused = Self.left
            }
            return event.type == .flagsChanged ? event : nil
        }
    }

    static let left = "That key is on the left, where many other shortcuts need it. Press the one to the right of the space bar. "
        + "If your keyboard has none there, press a combination, such as Control + Option + S."

    private func choose(_ new: Shortcut) {
        stop()
        refused = new == .stop ? "It stops ClickWing." : new == other.shortcut ? other.why : nil
        if refused == nil { save(new) }
    }

    private func stop() {
        if let listener { NSEvent.removeMonitor(listener) }
        if listener != nil { (model.choosingShortcut, refused) = (false, nil) }
        listener = nil
    }
}

/// A list of apps the person adds to and takes from.
private struct AppList: View {
    let apps: [AppEntry]
    let change: ([AppEntry]) -> Void
    @State private var problem: String?

    var body: some View {
        if let problem { Callout(kind: .notice, title: "That app was not added", text: problem) }
        if !apps.isEmpty {
            Card {
                ForEach(apps, id: \.bundleId) { app in
                    HStack(spacing: RK.space.s12) {
                        VStack(alignment: .leading, spacing: 0) {
                            Text(verbatim: app.name).type(RK.type.ui).foregroundStyle(RK.color.ink)
                            Text(verbatim: app.bundleId).type(RK.type.code).foregroundStyle(RK.color.inkMuted)
                        }
                        Spacer(minLength: 0)
                        IconButton(icon: "trash", label: "Remove \(app.name)") {
                            change(apps.filter { $0 != app })
                        }
                    }
                }
            }
            addMenu.buttonStyle(.rkSecondary)
        } else {
            addMenu.buttonStyle(BlockButtonStyle())
        }
    }

    /// The apps that are open now, then any other.
    private var addMenu: some View {
        Menu("Add an app") {
            ForEach(open, id: \.self) { url in
                Button(url.deletingPathExtension().lastPathComponent) { add([url]) }
            }
            Divider()
            Button("Choose another app…", action: choose)
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .fixedSize()
    }

    private var open: [URL] {
        NSWorkspace.shared.runningApplications
            .filter { $0.activationPolicy == .regular && $0.bundleIdentifier != Bundle.main.bundleIdentifier }
            .compactMap(\.bundleURL)
            .sorted { $0.lastPathComponent.localizedCompare($1.lastPathComponent) == .orderedAscending }
    }

    private func choose() {
        let panel = NSOpenPanel()
        panel.directoryURL = URL(filePath: "/Applications")
        panel.allowedContentTypes = [.applicationBundle]
        panel.allowsMultipleSelection = true
        panel.prompt = "Add"
        if panel.runModal() == .OK { add(panel.urls) }
    }

    private func add(_ urls: [URL]) {
        problem = nil
        var new = apps
        for url in urls {
            guard let app = Identity.app(at: url) else {
                problem = "\(url.lastPathComponent) is not signed by a developer Apple knows, so ClickWing could "
                    + "not tell it from a copy."
                continue
            }
            if !new.contains(where: { $0.bundleId == app.bundleId && $0.teamId == app.teamId }) { new.append(app) }
        }
        change(new)
    }
}

struct AllowedSection: View {
    let model: Model

    var body: some View {
        Note(
            "ClickWing reads and uses only these apps. What it reads goes to the engine you chose, as part of your "
                + "request.")
        AppList(apps: model.settings.allowed) { new in model.change { $0.allowed = new } }
    }
}

struct ProtectedSection: View {
    let model: Model

    var body: some View {
        Note(
            "ClickWing never reads or uses these, even if you ask. Password managers, Keychain Access, password "
                + "fields and macOS's own security dialogs are always protected. Add others, such as your bank's app.")
        AppList(apps: model.settings.protected) { new in model.change { $0.protected = new } }
        Card {
            SwitchRow(
                label: "Extra care after web, mail and messages",
                description: "Once it has read one of those, ClickWing asks before it changes anything in another "
                    + "app, because a page or a message can hold instructions meant for the AI.",
                on: Binding(
                    get: { model.settings.cautionRule }, set: { on in model.change { $0.cautionRule = on } }))
        }
    }
}

struct PrivacySection: View {
    let model: Model
    @State private var cleared = false
    @State private var problem: String?

    var body: some View {
        if onThisMac(settings: model.settings) {
            Callout(kind: .success, title: "Local only", text: "With this engine, nothing you ask or show leaves this Mac.")
        } else {
            Callout(
                kind: .info, title: "What leaves this Mac",
                text: "Your request and the text of the apps it uses go to \(model.settings.engine.provider). How long "
                    + "they are kept there is set by your account with that provider."
                    + (model.settings.engine == .claudeCode
                        ? " Claude Code follows its own settings for anything else it sends." : ""))
        }
        AccessibilityCard(access: model.access)
        VoiceCard(access: model.access)
            .task { await model.access.watch() }
        Card {
            row("Screen content", "Kept in a private folder only while a request runs, then deleted.")
            row("API keys", "In your Keychain only.")
            row("Analytics", "None. ClickWing sends no usage data.")
        }
        Card {
            row("Logs", "The time, the app, the kind of step and what was decided. Never what is on the screen or typed.")
            HStack(spacing: RK.space.s8) {
                Button("Show logs") {
                    let logs = FileManager.default.urls(for: .libraryDirectory, in: .userDomainMask)[0]
                    NSWorkspace.shared.open(logs.appending(path: "Logs/ClickWing"))
                }
                .buttonStyle(.rkSecondary)
                Button("Clear logs", action: clear).buttonStyle(.rkSecondary)
                if cleared { StatusChip(kind: .ready, text: "Cleared") }
            }
            if let problem { Note(problem) }
        }
    }

    private func row(_ title: String, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(title).type(RK.type.ui).foregroundStyle(RK.color.ink)
            Note(text)
        }
        .accessibilityElement(children: .combine)
    }

    private func clear() {
        do {
            try model.core.clearLogs()
            (cleared, problem) = (true, nil)
        } catch {
            (cleared, problem) = (false, error.reason)
        }
    }
}

struct UpdatesSection: View {
    var body: some View {
        Card {
            HStack(spacing: RK.space.s8) {
                let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String
                Text("ClickWing \(version ?? "")").type(RK.type.ui).foregroundStyle(RK.color.ink)
                if isDevelopment() { StatusChip(kind: .neutral, text: "Development build") }
            }
            Note("This build does not update itself.")
        }
    }
}

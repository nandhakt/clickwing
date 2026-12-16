import AVFoundation
import ApplicationServices
import Speech

/// What macOS lets ClickWing do, looked at live (spec: Onboarding). Two permissions and no other:
/// Accessibility, and Microphone for push-to-talk. Nothing here asks by itself.
@MainActor @Observable
final class Access {
    enum Microphone { case notAsked, allowed, denied }
    enum SpeechModel: Equatable {
        case unknown, missing, downloading(Double), ready
        /// Why there will be none, or why the last try failed.
        case unsupported(String), failed(String)
    }

    /// The Accessibility pane's name in System Settings. The pinned driver's guidance gives the
    /// second one; it was not seen on a Mac yet (docs/PHASE0.md).
    static let pane = pane(onMacOS: ProcessInfo.processInfo.operatingSystemVersion.majorVersion)
    static func pane(onMacOS major: Int) -> String { major >= 27 ? "Device Control and Data Access" : "Accessibility" }

    private(set) var accessibility: Bool
    private(set) var microphone: Microphone
    private(set) var speech: SpeechModel
    /// False in a test, where what it was made with stays.
    @ObservationIgnored private let live: Bool

    init() {
        (live, accessibility, microphone, speech) = (true, false, .notAsked, .unknown)
        refresh()
    }

    init(accessibility: Bool, microphone: Microphone = .notAsked, speech: SpeechModel = .missing) {
        (live, self.accessibility, self.microphone, self.speech) = (false, accessibility, microphone, speech)
    }

    func refresh() {
        guard live else { return }
        let trusted = AXIsProcessTrusted()
        if trusted != accessibility { accessibility = trusted }
        let heard: Microphone = switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .authorized: .allowed
        case .notDetermined: .notAsked
        default: .denied
        }
        if heard != microphone { microphone = heard }
    }

    /// Looks again every second, for as long as a view that shows it is open.
    func watch() async {
        while !Task.isCancelled {
            refresh()
            try? await Task.sleep(for: .seconds(1))
        }
    }

    /// macOS's own prompt, which also puts ClickWing in the pane's list. It comes once; after that
    /// only the pane helps.
    func askAccessibility() {
        guard live else { return }
        _ = AXIsProcessTrustedWithOptions(["AXTrustedCheckOptionPrompt": true] as CFDictionary)
    }

    func askMicrophone() async {
        guard live else { return }
        _ = await AVCaptureDevice.requestAccess(for: .audio)
        refresh()
        // The one other thing that speaking needs, so nobody has to ask for it.
        if microphone == .allowed, speech == .missing { await fetchSpeech() }
    }

    /// Why push-to-talk cannot start. A model not yet looked for is found out by trying.
    var cannotListen: String? {
        switch (microphone, speech) {
        case (.notAsked, _): "ClickWing may not use the microphone yet. Allow it in Settings, under Privacy."
        case (.denied, _): "The microphone is off for ClickWing. Turn it on in System Settings, under Privacy & Security, Microphone."
        case (_, .missing), (_, .failed): Dictation.Failed.noModel.localizedDescription
        case (_, .downloading): "The speech model is still downloading."
        case (_, .unsupported(let why)): why
        case (.allowed, .unknown), (.allowed, .ready): nil
        }
    }

    // MARK: Apple's speech model, for the language this Mac uses

    func checkSpeech() async {
        guard live else { return }
        if case .downloading = speech { return }
        guard let model = await Dictation.transcriber() else {
            let language = Locale.current.localizedString(forLanguageCode: Locale.current.language.languageCode?.identifier ?? "")
            speech = .unsupported("macOS has no speech model for \(language ?? "this Mac's language") yet. You can type your requests.")
            return
        }
        speech = await AssetInventory.status(forModules: [model]) == .installed ? .ready : .missing
    }

    func fetchSpeech() async {
        guard live, let model = await Dictation.transcriber() else { return }
        speech = .downloading(0)
        do {
            // Nil when there is nothing left to download.
            if let request = try await AssetInventory.assetInstallationRequest(supporting: [model]) {
                let progress = request.progress
                let watching = Task {
                    while !Task.isCancelled {
                        speech = .downloading(progress.fractionCompleted)
                        try? await Task.sleep(for: .milliseconds(200))
                    }
                }
                defer { watching.cancel() }
                try await request.downloadAndInstall()
            }
            speech = .ready
        } catch {
            speech = .failed(error.localizedDescription)
        }
    }
}

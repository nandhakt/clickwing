import SwiftUI

enum SettingsSection: String, CaseIterable {
    case engine = "Engine"
    case shortcuts = "Shortcuts"
    case allowed = "Allowed apps"
    case protected = "Protected apps"
    case privacy = "Privacy"
    case updates = "Updates"
}

@MainActor
final class SettingsWindow {
    private let model: Model
    private let place = SettingsPlace()
    private var window: NSWindow?

    init(model: Model) { self.model = model }

    func show(_ section: SettingsSection? = nil) {
        if let section { place.section = section }
        let window = window ?? make()
        self.window = window
        NSApp.activate()
        window.makeKeyAndOrderFront(nil)
    }

    private func make() -> NSWindow {
        let window = NSWindow(contentViewController: NSHostingController(rootView: SettingsView(model: model, place: place)))
        window.title = "ClickWing Settings"
        window.styleMask = [.titled, .closable, .miniaturizable]
        window.isReleasedWhenClosed = false
        window.center()
        return window
    }
}

/// Which section is open.
@MainActor @Observable
final class SettingsPlace {
    var section = SettingsSection.engine
}

struct SettingsView: View {
    let model: Model
    @Bindable var place: SettingsPlace

    var body: some View {
        HStack(alignment: .top, spacing: RK.space.s24) {
            VerticalTabs(items: SettingsSection.allCases.map(tab), selection: $place.section)
            ScrollView {
                VStack(alignment: .leading, spacing: RK.space.s16) {
                    Text(place.section.rawValue).type(RK.type.sectionHeading).foregroundStyle(RK.color.title)
                        .accessibilityAddTraits(.isHeader)
                    if model.settingsRefused { RefusedCallout(model: model) }
                    if let problem = model.saveProblem {
                        Callout(kind: .notice, title: "That change was not saved", text: problem)
                    }
                    section
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                // Room for the focus ring and the shadow, which a scroll view cuts off.
                .padding(RK.space.s4)
            }
            .scrollIndicators(.automatic)
        }
        .padding(RK.space.s16)
        .frame(width: Metrics.settingsWidth, height: Metrics.settingsHeight)
        .background(RK.color.bg)
        .task(id: model.settings.engine) { await model.checkEngine() }
    }

    @ViewBuilder private var section: some View {
        switch place.section {
        case .engine: EngineSection(model: model)
        case .shortcuts: ShortcutsSection(model: model)
        case .allowed: AllowedSection(model: model)
        case .protected: ProtectedSection(model: model)
        case .privacy: PrivacySection(model: model)
        case .updates: UpdatesSection()
        }
    }

    private func tab(_ section: SettingsSection) -> TabItem<SettingsSection> {
        func item(
            _ summary: String?, _ icon: String, _ line: Color, _ fill: Color, code: Bool = false
        ) -> TabItem<SettingsSection> {
            TabItem(
                id: section, label: section.rawValue, summary: summary, code: code, icon: icon, line: line, fill: fill)
        }
        let s = model.settings
        switch section {
        case .engine:
            let state = model.engineStates[s.engine]?.chip(s.engine).text.lowercased()
            let summary = [s.engine.label, state].compactMap(\.self).joined(separator: ", ")
            return item(summary, "robot", RK.color.iconBlue, RK.color.iconBlueFill)
        case .shortcuts:
            return item(s.shortcut.label, "keyboard", RK.color.iconCyan, RK.color.iconCyanFill, code: true)
        case .allowed:
            return item(count(s.allowed), "check-square", RK.color.iconGreen, RK.color.iconGreenFill)
        case .protected:
            return item("Always blocked", "shield-check", RK.color.iconRose, RK.color.iconRoseFill)
        case .privacy:
            return item(nil, "lock-simple", RK.color.iconAmber, RK.color.iconAmberFill)
        case .updates:
            return item(nil, "arrows-clockwise", RK.color.iconSlate, RK.color.iconSlateFill)
        }
    }

    private func count(_ apps: [AppEntry]) -> String {
        apps.isEmpty ? "None yet" : apps.count == 1 ? "1 app" : "\(apps.count) apps"
    }
}

extension EngineState {
    func chip(_ engine: EngineId) -> (kind: StatusChip.Kind, text: String) {
        switch self {
        case .ready: (.ready, "Ready")
        case .notInstalled: (.attention, "Not found")
        case .notSignedIn: (.attention, engine == .claudeCode ? "Not signed in" : "No API key")
        case .failed: (.failed, "Not ready")
        }
    }
}

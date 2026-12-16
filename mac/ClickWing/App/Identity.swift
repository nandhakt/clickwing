import AppKit
import Security

/// Who an app is: its bundle ID and the team that signed it, checked by macOS. Anything that is
/// unsigned, signed by no known authority, or not the only app of its name is nobody (nil).
enum Identity {
    /// Stands for the team of an app that is part of macOS: those name none. Team IDs are ten
    /// characters, so no other app can have it.
    static let apple = "Apple"

    /// The app the model named: a running one first, then one that can be opened.
    static func named(_ name: String) -> AppIdentity? {
        let running = NSWorkspace.shared.runningApplications.filter {
            $0.activationPolicy != .prohibited && $0.localizedName?.caseInsensitiveCompare(name) == .orderedSame
        }
        if !running.isEmpty {
            // Two apps of one name: the gate could check one and the driver use the other.
            guard Set(running.map(\.bundleURL)).count == 1, let app = running.first, let id = app.bundleIdentifier
            else { return nil }
            return team(of: app.processIdentifier).map { AppIdentity(bundleId: id, teamId: $0) }
        }
        return installed(name).flatMap(app(at:)).map { AppIdentity(bundleId: $0.bundleId, teamId: $0.teamId) }
    }

    /// An app on disk, for the lists in Settings.
    static func app(at url: URL) -> AppEntry? {
        guard let id = Bundle(url: url)?.bundleIdentifier else { return nil }
        var code: SecStaticCode?
        guard SecStaticCodeCreateWithPath(url as CFURL, [], &code) == errSecSuccess, let code,
            let team = team(of: code, valid: {
                // The resources are left out: checking a large app's takes seconds.
                SecStaticCodeCheckValidity(code, SecCSFlags(rawValue: kSecCSDoNotValidateResources), $0)
            })
        else { return nil }
        let name = FileManager.default.displayName(atPath: url.path)
        return AppEntry(name: name.replacing(/\.app$/, with: ""), bundleId: id, teamId: team)
    }

    /// The bundle ID of a running program, for the action log. Nil for one that is in no bundle.
    static func bundleId(of pid: pid_t) -> String? {
        if let app = NSRunningApplication(processIdentifier: pid) { return app.bundleIdentifier }
        // A program with no windows is unknown to Launch Services: its own path says where it is.
        var path = [UInt8](repeating: 0, count: 4 * Int(MAXPATHLEN))
        let length = Int(proc_pidpath(pid, &path, UInt32(path.count)))
        guard length > 0 else { return nil }
        let folder = URL(filePath: String(decoding: path.prefix(length), as: UTF8.self)).deletingLastPathComponent()
        guard folder.path.hasSuffix("/Contents/MacOS") else { return nil }
        return Bundle(url: folder.deletingLastPathComponent().deletingLastPathComponent())?.bundleIdentifier
    }

    static var ownTeam: String? { team(of: getpid()) }

    private static func installed(_ name: String) -> URL? {
        guard !name.contains("/"), !name.hasPrefix(".") else { return nil }
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        let folders = [
            "/Applications", "/Applications/Utilities", "/System/Applications",
            "/System/Applications/Utilities", "\(home)/Applications",
        ]
        let found = folders.map { URL(filePath: "\($0)/\(name).app") }
            .filter { FileManager.default.fileExists(atPath: $0.path) }
        return found.count == 1 ? found[0] : nil
    }

    /// The team of a running process, checked as it runs.
    private static func team(of pid: pid_t) -> String? {
        var code: SecCode?
        var disk: SecStaticCode?
        let who = [kSecGuestAttributePid: pid] as CFDictionary
        guard SecCodeCopyGuestWithAttributes(nil, who, [], &code) == errSecSuccess, let code,
            SecCodeCopyStaticCode(code, [], &disk) == errSecSuccess, let disk
        else { return nil }
        return team(of: disk, valid: { SecCodeCheckValidity(code, [], $0) })
    }

    private static func team(of code: SecStaticCode, valid: (SecRequirement) -> OSStatus) -> String? {
        func meets(_ text: String) -> Bool {
            var requirement: SecRequirement?
            guard SecRequirementCreateWithString(text as CFString, [], &requirement) == errSecSuccess, let requirement
            else { return false }
            return valid(requirement) == errSecSuccess
        }
        if meets("anchor apple") { return apple }
        var info: CFDictionary?
        let flags = SecCSFlags(rawValue: kSecCSSigningInformation)
        guard SecCodeCopySigningInformation(code, flags, &info) == errSecSuccess,
            let team = (info as? [CFString: Any])?[kSecCodeInfoTeamIdentifier] as? String,
            team.wholeMatch(of: /[A-Z0-9]{10}/) != nil
        else { return nil }
        // The name alone proves nothing: Apple's certificate for that team must have signed it, or
        // the App Store, which signs for the team it names.
        let developer = "anchor apple generic and certificate leaf[subject.OU] = \"\(team)\""
        let store = "anchor apple generic and certificate leaf[field.1.2.840.113635.100.6.1.9]"
        return meets(developer) || meets(store) ? team : nil
    }
}

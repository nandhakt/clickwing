import SwiftUI

/// ClickWing's own layout: sizes that neither `tokens.json` nor DESIGN.md gives. Written by
/// hand. Everything the kit does give is in Tokens.swift.
enum Metrics {
    // Components
    static let radioDot: CGFloat = 6
    static let chipDot: CGFloat = 6
    static let chipPadding: CGFloat = 2
    static let actionIcon: CGFloat = 16
    static let tooltipDelay = Duration.milliseconds(500)

    // Overlay
    static let arrowLength: CGFloat = 44
    static let arrowHead: CGFloat = 10
    static let overlayLabelWidth: CGFloat = 320

    // Windows
    static let tabsWidth: CGFloat = 212
    static let panelWidth: CGFloat = 560
    static let panelTextHeight: CGFloat = 260
    static let trustedWidth: CGFloat = 480
    static let trustedIcon: CGFloat = 40
    static let settingsWidth: CGFloat = 780
    static let settingsHeight: CGFloat = 600
    static let setupWidth: CGFloat = 640
    static let setupHeight: CGFloat = 640
}

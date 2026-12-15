import SwiftUI

/// The sizes that DESIGN.md gives in words (section 4 and 6) and `tokens.json` does not hold.
/// Written by hand, each with the component it belongs to. A view uses these or the tokens.
enum Metrics {
    static let hairline: CGFloat = 1

    // FormField
    static let fieldText = TypeStyle(family: "SN Pro", size: 14.5, lineHeight: 20, weight: .medium)
    static let fieldLabel = TypeStyle(family: "SN Pro", size: 13.5, lineHeight: 18, weight: .semibold)
    static let smallText = TypeStyle(family: "SN Pro", size: 12.5, lineHeight: 18, weight: .medium)
    static let focusRing: CGFloat = 3
    static let focusRingOpacity = 0.2

    // BlockButton, default size
    static let blockHeight: CGFloat = 44
    static let blockDepth: CGFloat = 4
    static let blockRadius: CGFloat = 12
    static let blockBorder: CGFloat = 2

    // Radio
    static let radio: CGFloat = 18
    static let radioBorder: CGFloat = 1.5
    static let radioDot: CGFloat = 6
    static let radioEdge: CGFloat = 2
    static let radioGap: CGFloat = 10
    static let radioFocus: CGFloat = 2

    // VerticalTabs
    static let tabHeight: CGFloat = 52
    static let tabsRadius: CGFloat = 12
    static let tabEdge: CGFloat = 2
    static let tabsWidth: CGFloat = 212

    // StatusChip and AgentTag
    static let chipBorderMix = 0.32
    static let chipDot: CGFloat = 6
    static let chipPadding: CGFloat = 2

    // Tooltip
    static let tooltip = TypeStyle(family: "SN Pro", size: 12.5, lineHeight: 18, weight: .semibold)
    static let tooltipRadius: CGFloat = 7
    static let tooltipDelay = Duration.milliseconds(500)

    // Icons
    static let icon: CGFloat = 18
    static let actionIcon: CGFloat = 16

    // Windows
    static let menuBarIcon: CGFloat = 18
    static let panelWidth: CGFloat = 560
    static let panelTextHeight: CGFloat = 260
    static let settingsWidth: CGFloat = 780
    static let settingsHeight: CGFloat = 600
}

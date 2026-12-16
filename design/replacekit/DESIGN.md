# ClickWing UI

Every screen ClickWing draws follows these rules. They come from the ReplaceKit App Design System, trimmed to what ClickWing uses and adapted to SwiftUI and AppKit.

- `tokens.json` holds every colour, type style, spacing, radius, size, shadow and component value. It is the only source for them.
- `logos/` holds ClickWing's mark, dark mark, lockups, stacked lockup and menu bar glyphs.
- The logo files and the ClickWing name are not covered by the repository's MIT licence (see `LICENSE.md` in this folder).

## 1. Tokens: one source, generated Swift

- `scripts/gen-tokens` reads `design/replacekit/tokens.json` and writes:
  - `mac/ClickWing/Design/Tokens.swift`: spacing, radius, size, type styles and the `component` group as constants;
  - one colour set per colour token in `mac/ClickWing/Assets.xcassets/Tokens/`, with Any and Dark appearances from the token's `light` and `dark` values.
- Views use token names only (`RK.color.ink`, `RK.space.s12`, `RK.radius.card`, `RK.component.tabHeight`). View code contains no hex values, no `Color(red:green:blue:)` and no literal numbers for padding or radius. CI searches `mac/` for these and fails the build.
- CI runs the generator again and fails if the output differs from what is committed.
- Pixel values in the tokens become points, one for one.
- Light and dark follow the system appearance. ClickWing has no theme switch of its own.

## 2. Colour

- **Accent:** `primary`, `link`, `title`, `highlight`, `block-top` and `block-side` are ClickWing's olive. White text on `primary` is 5.3:1. `link` passes 4.5:1 on `bg` in both themes.
- **`primary` against a dark ground:** it is under 3:1 there. An icon, outline, border or focus ring that must stand out from the ground uses `primary` in light mode and `link` in dark mode. In code that is `RK.color.link` alone: its light value is `primary`'s. Fills that carry white text or a white mark (the primary Button, `block-top`, a switch that is on) stay `primary` in both.
- **Logo colours** (`logo-clickwing-top`, `logo-clickwing-side`) are for the logo only. White text on the dark-mode logo top (#8A8726) is 3.8:1, so never put text on it.
- **Status colours** carry meaning, never brand: blue for in progress or info, green for done or ready, amber for needs action, red for failed or blocked, neutral for paused or idle. Always pair the colour with a word.
- **Purple means the model.** It is used for nothing else (section 5).

## 3. Type

- **SN Pro** for all text. **JetBrains Mono** for key names, shortcuts, API keys, file paths and the exact terminal line in a confirmation. Both are SIL OFL 1.1: bundle the files under `mac/ClickWing/Fonts/`, register them with `ATSApplicationFontsPath`, and add both licence texts to `third_party/NOTICE`.
- Styles: `section-heading` (22), `body` (15), `ui` (14), `label` (13), `table-head` (12.5), `chip` (12), `code` (13).
- Sentence case everywhere. Button labels are two or three words, starting with a verb: "Allow once", "Open Settings".

## 4. Components

Build each as a SwiftUI view or style in `mac/ClickWing/Design/Components/`, with the names below.

**Button.** Radius `radius-button`, height `control-height` (32), or `control-height-lg` (36) inside callouts and cards.
- Primary: `primary` fill, `on-primary` text, semibold. One per view.
- Secondary: `bg` fill, `line-strong` border, `ink` text.
- Ghost: no fill, `ink-secondary` text, `bg-muted` on hover. For toolbars.
- Icon-only: any of the three with just an icon, plus an accessibility label and a Tooltip.

**BlockButton.** The logo cube as a button: a flat `block-top` face with a `block-button-border` (2) border, and a solid `block-side` edge falling down and to the left.
- Sizes: the tokens `block-button-height`, `-depth` and `-radius`, with `-sm` and `-lg` for the other two. Small is 36 (depth 3, radius 10), default 44 (4, 12), large 56 (5, 14).
- Pressing moves the face down-left by the depth. Disabled is grey and flat.
- Secondary: `block-secondary-top` face, `block-secondary-side` edge, `ink` label.
- Use it for brand moments only: onboarding's last step and empty states. Never use it in the consent or confirmation panels.

**FormField.**
- Control: `field-height` (40), `radius-field`, `bg` with a `border-width` (1) `line-control` border, `field-text` (14.5 medium) in `ink`, and the placeholder in `ink-muted`, light and dark. `ink-faint` is too pale for text that must be read.
- Label: above the control, `field-label` (13.5 semibold), no colon. Mark optional fields "Optional", not required ones.
- Focus: a border in `primary` (`link` in dark mode) with a `focus-ring` (3) ring of the same colour at `focus-ring-opacity` (20%). Never remove it.
- Errors: a `danger-text` border, and a `help-text` (12.5) line under the field saying how to fix it.
- API keys are shown in `code`, masked.

**Checkbox and Radio.** `choice-size` (18); the checkbox has `checkbox-radius` (5), the radio is round.
- Unchecked: `bg` with a `choice-border` (1.5) `line-control` border.
- Checked: the cube, a `block-top` face with a `block-side` border and a `choice-edge` (2) edge down-left, and a white check or dot.
- Focus: a `choice-focus` (2) outline in `primary` (`link` in dark mode).
- The label (`ui`) sits `choice-gap` (10) to the right; an optional description (`help-text`, `ink-muted`) sits under it; the whole row is clickable.
- Use a switch, not a checkbox, for settings that apply at once.

**VerticalTabs.** The Settings window's sections: Engine, Shortcuts, Allowed apps, Protected apps, Privacy, Updates.
- Track: `bg-subtle` with a `line-strong` border and `tabs-radius` (12).
- Tab: at least `tab-height` (52) tall, with an `icon-size` (18) icon, a label and an optional one-line summary in `ink-muted` ("Claude Code, ready").
- The selected tab rises as a `block-secondary-top` block with a `tab-edge` (2) edge, its icon in `primary` in light mode and `link` in dark mode.
- Up and down arrows move between tabs.

**Callout.** The one coloured card: a pastel fill, a matching `border-width` border, a duotone icon, `radius-card`, padding `space-14` by `space-16`.
- Notice (`notice-bg`, `notice-line`): something needs the person.
- Info (`info-bg`, `info-line`): context.
- Success (`success-bg`, `success-line`): something finished.
- Lead with a bold phrase. Use a full border, never a left bar.

**StatusChip.** Engine and app states.
- `bg` ground; text and dot in the status ink; border is the ink mixed into `bg` by `chip-border-mix` (32%).
- `chip` type, `radius-button`, one or two words.

**AgentTag.** The StatusChip shape in `purple-ink`, with a diamond in place of the dot. Marks model content (section 5).

**Tooltip.** On every icon-only control, shown on hover and keyboard focus.
- Inverted: `ink` ground, `bg` text, `tooltip-text` (12.5 semibold), `tooltip-radius` (7).
- Short verb labels, never anything that isn't also in the accessibility label.

**ProgressBar.** Speech model download and onboarding progress.
- `progress-height` (8) `bg-track` track, `radius-progress`, flat fill in `progress-blue`, or `progress-green` when done.

**Card and panel.** `bg` fill, `border-width` `line-card` border, `radius-card`, `shadow-card`, padding `space-14` by `space-16`.
- Colour goes in chips and callouts, never in card fills.
- No vibrancy or blur behind text, so contrast stays as the tokens promise.

**Icons.** Phosphor (MIT; add its licence to `third_party/NOTICE`).
- Duotone in navigation and callouts: a line colour `icon-<colour>` with fill `icon-<colour>-fill`, `icon-size` (18) to `icon-size-lg` (20).
- Regular weight for actions.
- Icons always sit beside a text label or carry an accessibility label.

## 5. Trusted UI and model UI never look alike

This is threat T12 in the spec, and it comes before any styling choice.

- **Model content is purple.** Its stated reason, its overlay shapes and its labels all use `purple-ink` and carry an AgentTag reading "AI". Nothing trusted is ever purple.
- **Trusted UI uses ClickWing's colours.** That covers the working outline, the confirmation target outline and the working pill, all in `primary` (outlines in `link` in dark mode), and the consent and confirmation panels, in `ink` on `bg`.
- **Confirmation panel:**
  - The gate's sentence is in `body` semibold.
  - Text to be typed and terminal lines are in `code` inside a `bg-subtle` box.
  - The model's reason sits below in a smaller block headed by an AgentTag reading "Model says".
  - Actions are a primary Button "Do it" (⌘↩) and a secondary Button "Cancel" (Esc). Flat buttons only.
- **Overlay:** the trusted outline is `outline-trusted` (3) in `primary` (`link` in dark mode); model shapes are `outline-model` (2) in `purple-ink`, with AgentTag labels. Model shapes never use `primary`, `link`, the BlockButton, the logo, or type larger or bolder than `ui`.

## 6. Where macOS comes first

- **The menu bar menu stays a native `NSMenu`**, unstyled.
- **System permission prompts and window chrome** are left as macOS draws them.
- **Menu bar icon:** `logos/clickwing-menubar-black.svg` as a template image (`isTemplate = true`), `menu-bar-icon` (18), so macOS tints it. The five states (idle, listening, working, waiting for you, paused) are small badges on it; until those are designed, use the plain glyph and say the state in the menu.
- **App icon:** built from `logos/clickwing-mark.svg` on the macOS icon grid, with `clickwing-mark-dark.svg` for the dark variant.
- **Panels:** `NSPanel`s styled as in section 4.
- **Motion:** respect Reduce Motion.

## 7. Logo use

- The mark is a keycap tile: olive top, a darker olive edge at the bottom, a white mouse with pale-yellow wings. Never recolour, rotate, stretch or outline it.
- The lockups read "ReplaceKit for Mac" over "ClickWing". Use the horizontal lockup by default, the stacked lockup in square spaces, and the mark alone under 24 px.
- Leave clear space of a third of the mark's width on every side.
- Use the dark files on dark grounds.

## 8. Checks before a UI milestone is done

- Screenshots of every panel and settings section, light and dark, attached to the pull request.
- VoiceOver reads every control, and everything works by keyboard.
- Text contrast meets 4.5:1 (3:1 for large text and non-text), using the token values.
- The CI checks for raw values and stale generated tokens pass.

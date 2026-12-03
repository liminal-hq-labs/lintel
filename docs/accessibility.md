# Accessibility

## v0 goals

- Every interactive widget exposes an AccessKit role, a name (always from `t()`), its state (checked, selected, expanded, disabled) and its actions.
- Everything works without a mouse. Tab order is the visual order. Focus is always a visible 2 px accent ring. Arrows move within composites (lists, menus, radio groups, tabs).
- Text fields expose their value, caret and selection as a text run with per-character lengths.
- Toasts and log errors are polite live regions: `Command::Announce` (or `Runtime::announce`) writes one of two live-region nodes in the window (UIK-99).
- A screen reader that connects after another one left is sent the whole tree again (UIK-100).
- Reduced motion is honoured, and a text-scale factor applies.

## Bridges

AT-SPI on Linux and UI Automation on Windows, both through accesskit_winit.

## Tests

- An accessibility-tree text golden per gallery page, and an automated check that no focusable node lacks a name.
- Linux: a live AT-SPI dump of the running window (a small Python client on a private accessibility bus), and a manual Orca pass per release.
- Windows: a scripted UIA dump in the Windows 11 VM against a golden, and a manual Narrator pass.

## What the spike showed

The tree exposes the window, title bar, the three window buttons, heading, paragraph, button, checkbox and text field with name, role, state and value (`UIK-41`). The same tree through UIA lists every control with a name and a control type (`UIK-44`). eframe's text run for Arabic is scrambled because it has no bidi (`UIK-45`).

## Out of scope for v0

macOS, rich-text accessibility, high-contrast themes, touch, automated screen-reader runs (manual Orca checks instead) and magnifier caret tracking.

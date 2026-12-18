# Theming

## One file, typed roles

`themes/tokens.json` is a vendored copy of the "Liminal HQ Design System" export, byte-identical to the Studio's. `themes/PROVENANCE.md` records its hash and `cargo xtask check-tokens` verifies it (add `--against <path>` to compare with the source). `lintel-tokens` resolves `{reference}` values and per-theme overrides into a typed `Theme`, with colours by semantic role and spacing, radius, type styles, shadows and motion. Widgets read roles, never hex values, so a theme change is data only.

## Themes

| Theme | What it is |
| --- | --- |
| `afterglow` | The default, and the darkest: near-black surfaces with the orange accent |
| `afterglow-dark` | The Dark theme: indigo-black surfaces with purple as the accent |
| `afterglow-charcoal` | A neutral grey ground (`#1f1f1f`) with the orange accent, between Dark and Light (`themes/afterglow-charcoal.json`) |
| `afterglow-light` | Warm paper surfaces with deeper brand colours |
| `afterglow-classic` | The boot palette: navy `#121741`, cream `#fff3de`, gold `#e89930`, opt-in (`themes/afterglow-classic.json`) |

The ladder, lightest to darkest, is `ThemeId::LADDER`: Light, Charcoal, Dark, Afterglow. True black and a blue theme are not themes: black is an override (below).

Charcoal's ground is the one `bg-app` line in its file; every other surface is mixed from it, so swapping the ground (the owner's other candidate is `#2b2b2b`) is that one line, or `surface.app` in an override. Text, muted text and nav text are neutral greys, and `colour-error` and `colour-info` are lightened to hold 4.5:1 on the raised surfaces on both grounds.

**System** follows the desktop's colour scheme: dark maps to `afterglow-dark` and light to `afterglow-light` (`ThemeId::for_system`). Until the desktop has said, System is dark.

## Type

Bundled Inter (body, 13 px base), Space Grotesk (headings) and JetBrains Mono (code), with their OFL licence texts in `fonts/`, so goldens are identical everywhere. Right-to-left text needs a bundled Arabic face (see `UIK-40` and `UIK-47` in `decisions.md`).

## Rules from the design system

- App chrome is solid; blur is only for floating and marketing surfaces.
- Hover lightens rather than darkens.
- Focus is a 2 px accent outline with an offset.
- Status is a 15% tint with full-hue text, or a 6 px dot.
- Everything is sentence case, with no all-caps.
- Motion: 120 ms for the title bar and frame, 140 ms for dialogs and switches, all ease-out; reduced motion turns it off.

## App-level overrides

A theme is a base plus an optional `ThemeOverride`: a partial map of roles to colours, named `group.field` (`surface.app`, `text.primary`, `accent.focus_ring`, `chrome.accent`; `ThemeOverride::roles()` lists all 88). `Theme::load_with(id, Some(&over))` lays it over any theme. An override of a `surface`, `text`, `border`, `accent`, `status` or `syntax` role changes the design token behind it, so what is derived from it follows (`surface.app` moves the colours mixed from it, `accent.accent` moves the chrome accent and its soft wash); a `chrome` or `editor` role changes that one slot and wins.

An app sets one at start (`ShellOptions::theme_override`) or at run time (`Command::set_theme_override`, `Command::clear_theme_override`). Core keeps it and re-applies it on every theme change, including the desktop's.

**Contrast gate.** The resolved theme is checked: body, secondary and muted text, links, the accent and status colours on the surfaces they sit on, the chrome's text, and the focus ring (4.5:1 text, 3:1 ring). A pair below its minimum and worse than without the override fails with `OverrideError::Contrast`, naming each pair, and the theme is not returned. Pairs a shipped theme already misses stay tolerated at their old ratio. A rejected `Command` leaves the previous override, writes the report to standard error and calls `App::theme_override_rejected`; a theme change the override would break draws that theme without it and keeps the override for the next one.

No translucency, no theme editor and no desktop accent following.

# Theming

## One file, typed roles

`themes/tokens.json` is a vendored copy of the "Liminal HQ Design System" export, byte-identical to the Studio's. `themes/PROVENANCE.md` records its hash and `cargo xtask check-tokens` verifies it (add `--against <path>` to compare with the source). `lintel-tokens` resolves `{reference}` values and per-theme overrides into a typed `Theme`, with colours by semantic role and spacing, radius, type styles, shadows and motion. Widgets read roles, never hex values, so a theme change is data only.

## Themes

| Theme | What it is |
| --- | --- |
| `afterglow` | The default dark theme |
| `afterglow-dark` | Indigo-black surfaces with purple as the accent |
| `afterglow-light` | Warm paper surfaces with deeper brand colours |
| `afterglow-classic` | The boot palette: navy `#121741`, cream `#fff3de`, gold `#e89930`, opt-in (`themes/afterglow-classic.json`) |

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

# Theme provenance

## tokens.json

The Liminal HQ Design System export, byte-identical to the Studio's copy.

- **Source path:** `liminal-installer/apps/studio/src/theme/tokens.json`
- **Source commit:** `35210d57b8c3d7ae9778df1d05405e9347f0c07e` (last commit to touch the file)
- **Copied:** 2026-12-03
- **SHA-256:** `7b5723e5c05fa3446f2a19b1c9978debfbe0d003ee73a8744cbbfafd286ef377`

`cargo xtask check-tokens` hashes `themes/tokens.json` and compares it with the SHA-256 above. `cargo xtask check-tokens --against <path>` also compares it with the source file at `<path>`, to catch drift.

To refresh: copy the new export over `tokens.json`, then update the commit, date and SHA-256 here in the same change, and run `cargo test -p lintel-tokens` (the contrast and snapshot tests may need a decision).

## Files that are ours

These are not vendored, and the hash check ignores them.

- **`afterglow-classic.json`:** the fourth theme, from the boot palette (navy `#121741`, cream `#fff3de`, gold `#e89930`). Its `colors` override the base `afterglow` values by token name.
- **`afterglow-charcoal.json`:** the fifth theme, a neutral grey overlay on the base `afterglow` values. `bg-app` is `#1f1f1f` and the other surfaces are mixed from it (WP-UIK-30; the other candidate ground is `#2b2b2b`).
- **`lintel.json`:** Lintel's own settings: the 13 px base size, the 12 px window radius, motion durations, the chrome's `--lic-*` slots (as references into the tokens) and the editor's syntax colours. The slots and editor colours are ported from the Studio's `chrome-map.css`.

## Where Lintel departs from the Studio

- **`danger-fg`** is `{text-inverse}`, where the Studio's `chrome-map.css` uses `{text-bright}`. Text on the danger fill measures 3.67:1 (Afterglow) and 2.72:1 (Afterglow light) with the Studio's choice, and 4.5:1 or better with this one.
- **Window radius** is 12 px, where the Studio's chrome uses 10 px (owner decision 30).

# Progress

A phase log, newest first. Each entry says what is done and what is next, so a fresh agent can resume from this file and `docs/work-packages.md`.

## 2026-12-03 — text and fonts (WP-UIK-5)

### Done

- `lintel-text` implements core's `TextMeasure` over parley and fontique (`TextSystem`, `Measurer`), with the four bundled OFL fonts (Inter, Space Grotesk, JetBrains Mono, Noto Sans Arabic) and no host font lookup unless the `system-fonts` feature and `FontOptions::with_system_fallback()` are both used.
- Shaping cache (two generations), line breaking, bidi runs and visual text, caret stops, caret movement by screen direction, hit testing and selection rectangles, and glyph runs (`GlyphRun`) as the hand-off to the display list.
- `fonts/PROVENANCE.md` records URL, version, SHA-256 and size of each font; `tests/fonts.rs` checks the hashes, the licences and the compiled bytes.
- Tests: a mixed Arabic and English line in visual order, caret stops across a ligature, an emoji fallback test, and a release benchmark test (1,000 cached labels in 54 µs against 5 ms).
- Evidence: `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-5/`.

### Next

- WP-UIK-4's scene text run replaces `GlyphRun` (UIK-60); `make validate` after merging both.
- WP-UIK-6 draws the glyph runs through vello_cpu.

## 2026-12-03 — repo scaffold and stubs (WP-UIK-1)

### Done

- labs-template applied: `AGENTS.md`, `CLAUDE.md`, `SPEC.md`, `docs/`, `scripts/check-headers.sh`, the banner check and a hero in Afterglow classic's navy, cream and gold.
- The workspace holds every crate in the layout. Each new crate has a stub `lib.rs` that registers its planned modules, with one file per widget in `lintel-widgets/src/`.
- `lintel-shell` has the `Platform` trait with empty `linux/` and `windows/` halves. `lintel-render` has the `Backend` trait with an empty `cpu.rs`, an empty `gpu/` and the `gpu` feature on by default. `lintel-core` has the `TextMeasure` and `WindowControls` traits.
- `apps/gallery` prints its version.
- `make validate` runs fmt, clippy with `-D warnings`, nextest, headers, `check-i18n`, `check-tokens`, `size`, `cargo deny` with the licence allowlist, markdownlint in Docker and the banner check.
- CI is one workflow with a job per gate, for Linux and Windows. Goldens, GPU parity and size are stubs until their packages land.
- The spike's findings and the plan's decisions are in `docs/decisions.md` as `UIK-1` to `UIK-56`.

### Next

- WP-UIK-4 (core: tree, app loop, layout, scene) and WP-UIK-5 (text and fonts) run together.
- Then WP-UIK-6 (CPU renderer and test harness), WP-UIK-7 (Linux platform shell) and WP-UIK-15 (Windows platform shell).

## 2026-12-03 — go decision

### Done

- The owner read the three spike reports and said go: Lintel first, Linux and Windows together in v0, the GPU backend required for v0, Afterglow as the default theme, bundled fonts at 13 px, the name Lintel, and a local-only repo.
- The spike's code stays on `spike/shell`, `spike/windows` and `spike/eframe`, unmerged.

### Not verified at the go

- The Wayland title bar and tiling on the owner's own desktop, Orca or Accerciser, IBus preedit and the GPU bench with vsync on the real adapter (`spikes/shell/OWNER-CHECK.md` on `spike/shell`).
- Windows 10 1809, any real GPU on Windows, and Win+arrow and right-edge resize on Windows.

## 2026-12-03 — spike, tokens and catalogue

### Done

- WP-UIK-0a (Linux shell and two-backend renderer spike), WP-UIK-0b (Windows title bar spike) and WP-UIK-0c (eframe baseline) ran; their numbers are in `docs/decisions.md` (`UIK-28` to `UIK-45`).
- WP-UIK-2 (design tokens crate) merged: `lintel-tokens`, `themes/` and `cargo xtask check-tokens`.
- WP-UIK-3 (message catalogue crate) merged: `lintel-i18n`, `messages/` and `cargo xtask check-i18n`.

## 2026-12-03 — repository created

### Done

- The initial commit: licences, the toolchain pin and the formatting rules, at `~/source/liminal-hq-labs/lintel`, local only.

# Progress

A phase log, newest first. Each entry says what is done and what is next, so a fresh agent can resume from this file and `docs/work-packages.md`.

## 2026-12-03 — CPU renderer and test harness (WP-UIK-6)

### Done

- `lintel-render`: `CpuBackend` draws a display list into a vello_cpu pixmap in two modes (golden: f32 pipeline, baseline SIMD, single threaded; fast: u8 pipeline, best SIMD), with fills, strokes, gradients, glyph runs, images, nine-slice images, clips and opacity layers. `cpu::Presenter` shows a frame through softbuffer. `Frame`, `Target::from_logical` and `Backend::read_frame` are new (UIK-90 to UIK-92).
- The nine-slice shadow images (`ShadowSpec`, `ShadowCache`), made with integer arithmetic only, so they are identical on every machine (UIK-93, UIK-94).
- The backend choice: `RendererChoice`, `GpuProbe`, `choose` and `create`, with `auto`, `cpu` and `gpu`. The GPU half is a stub until WP-UIK-17 (UIK-96).
- `lintel-test`: `Harness` (build an app with real text, script pointer, wheel, keyboard, Tab and text input, find widgets by accessible name, `assert_png(name, scale)`, `assert_a11y(name)`), `golden` (PNG and text goldens, `LINTEL_UPDATE_GOLDEN=1`, failure artefacts), `parity` (the UIK-25 metric and heat maps) and `SharedText` (UIK-97 to UIK-100).
- `scripts/goldens-docker.sh`: verifies, or with `--update` rewrites, the goldens inside the `rust:1.98` image.
- Goldens in `tests/golden/`: `app/` (a reference-widget app at rest, hovered, tab-focused, in the light theme and in Arabic, each at 1x and 2x, with accessibility text) and `scene/` (shapes, strokes, a gradient, clips, an opacity layer, images, shadows and a nine-slice, each at 1x and 2x).
- Tests: byte-identical frames across runs and harnesses, the golden checks (missing, different, resized, rewritten, text), clip, layer, scale, seam and shadow behaviour, and the choice table.
- Host versus Docker: all 25 goldens (22 PNGs and 3 accessibility texts) pass byte for byte in `rust:1.98` (rustc 1.98.1) after being made on the host (rustc 1.98.0).
- Budget (release, busy machine, p95): fast mode 5.57 ms at 1x and 12.28 ms at 2x for a 1280 by 800 window, against 8 and 16.

### Not verified

- `cpu::Presenter` has not been run against a real window; only its pixel packing is tested. The shells (WP-UIK-7, WP-UIK-15) are its first users.
- Windows: the goldens have not been compared on Windows (the Windows CI job does that); the Wine and VM runs belong to WP-UIK-15.
- The `gpu` arm is a stub; no GPU frame has been compared with these goldens.
- The speed budget was measured while other agents were building, with a synthetic list of about 800 items and no text. A release run on a quiet machine with the gallery is still to come.
- Text in goldens is drawn through the harness's `SharedText`, not `lintel-text`'s `Measurer`, which does not yet draw glyphs.

### Next

- WP-UIK-17 (GPU backend and parity checks) replaces `probe_gpu` and the `gpu` arm of `create`, and feeds GPU frames to `parity`.
- The shells call `choose` and `create`, and hand `Presenter` their window.
- `make goldens` and the CI goldens job should call `cargo nextest run -p lintel-test` and `scripts/goldens-docker.sh` (they are stubs today).

## 2026-12-03 — core (WP-UIK-4)

### Done

- `lintel-scene`: the display list (fills, strokes, glyph runs, images, nine-slice images, clips, opacity layers) on peniko and kurbo, with a text dump and a balance check. Its `GlyphRun` has the fields of `lintel-text`'s (UIK-60, UIK-70).
- `lintel-core`: `App`, `Element`, `Task`, `Command`, `Proxy`, widget ids and the state map, and a headless `Runtime` that rebuilds the view after each message, routes pointer, keyboard, IME, paste and window events, orders focus and paints the ring, lays out through taffy with right-to-left mirroring (`row`, `column`, `stack`, `grid`, `scroll`, `spacer`), builds the AccessKit tree, and exposes `WindowControls` and `WindowAction`.
- `Label` and `Button` as reference widgets, and `FakeMeasure`, a deterministic text measurer for tests.
- `TextMeasure` gained two methods with default bodies (UIK-69).
- Tests: focus order, Tab wrap and disabled skipping, ring visibility, right-to-left mirroring of rows, padding, grids and stacks, accessibility-tree text for the reference widgets (golden), state surviving rebuilds (keyed and path ids, scroll offset), event routing, IME and paste to the focused widget, idle events that change nothing, tasks, proxy and commands.
- Budget: 501 elements rebuilt and laid out in a median of 0.49 ms against 2 ms (UIK-76).

### Not verified

- Core has not been driven with `lintel-text`'s real shaping: that needs `Measurer` (or a sibling) to override `measure_styled` and `glyph_runs`, mapping core's `TextStyle` onto its own.
- No pixels were drawn; the display list is checked as text only.
- Wire-up to winit, accesskit_winit and a real IME is the shells' work (WP-UIK-7, WP-UIK-15).

### Next

- Adapt `lintel-text`'s `Measurer` to the two new `TextMeasure` methods.
- WP-UIK-6 (CPU renderer and test harness), WP-UIK-7 (Linux platform shell) and WP-UIK-15 (Windows platform shell).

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

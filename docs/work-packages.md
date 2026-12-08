# Work packages

Every package has one builder, one branch and one merge to `main`. Evidence goes to `~/Documents/Liminal HQ/Rust UI toolkit/<package>/`. Always pair a package code with its plain name in reports.

Rules for running packages together:

- At most three builders at once.
- Packages that own the same files never run together.
- The scaffold registered every module in each crate's `lib.rs`, so widget packages never edit `lib.rs`.
- `lintel-shell`'s `Platform` trait is the seam between the Linux and Windows halves. A change to it is agreed through the orchestrator.

## Waves

| Wave | Package | Depends on | Status |
| --- | --- | --- | --- |
| 1 | WP-UIK-0a (Linux shell and two-backend renderer spike) | none | Done, on `spike/shell` |
| 1 | WP-UIK-0b (Windows title bar spike) | WP-UIK-0a's first commit | Done, on `spike/windows` |
| 1 | WP-UIK-0c (eframe baseline) | the repo init | Done, on `spike/eframe` |
| 1 | WP-UIK-2 (design tokens crate) | WP-UIK-0c | Merged |
| 1 | WP-UIK-3 (message catalogue crate) | a free slot | Merged |
| 2 | WP-UIK-1 (repo scaffold and stubs) | the go | This change |
| 3 | WP-UIK-4 (core: tree, app loop, layout, scene) | WP-UIK-1 | Done, on `feat/core` |
| 3 | WP-UIK-5 (text and fonts) | WP-UIK-1 | Built on `feat/text`, awaiting merge |
| 4 | WP-UIK-6 (CPU renderer and test harness) | WP-UIK-4, WP-UIK-5 | |
| 4 | WP-UIK-7 (Linux platform shell) | WP-UIK-4 | |
| 4 | WP-UIK-15 (Windows platform shell) | WP-UIK-4 | |
| 5 | WP-UIK-17 (GPU backend and parity checks) | WP-UIK-6 | |
| 5 | WP-UIK-8 (window chrome, Linux and Windows styles) | WP-UIK-6, WP-UIK-7, WP-UIK-15 | |
| 5 | WP-UIK-9 (form controls) | WP-UIK-6 | |
| 5 | WP-UIK-10 (menus) | WP-UIK-6, a free slot | |
| 6 | WP-UIK-11 (lists and navigation) | WP-UIK-9 | |
| 6 | WP-UIK-12 (progress, log view and toasts) | WP-UIK-9 | |
| 6 | WP-UIK-13 (dialogs and file picker, both platforms) | WP-UIK-7, WP-UIK-8, WP-UIK-15 | |
| 7 | WP-UIK-14 (gallery, evidence and gates) | all of wave 6 | Built on `feat/gallery`, awaiting merge |
| 7 | WP-UIK-16 (Linux system appearance) | WP-UIK-7 | |

Windows is not a late port: WP-UIK-15 runs beside the Linux shell. The GPU backend lands in wave 5, before the chrome and widgets need it on screen.

## File ownership

| Package | Owns | Must not touch |
| --- | --- | --- |
| WP-UIK-1 (repo scaffold and stubs) | Repo root files, `docs/**`, `.github/**`, every crate's `lib.rs` and `Cargo.toml`, `apps/gallery/**` | `crates/lintel-tokens/src/**`, `crates/lintel-i18n/src/**` |
| WP-UIK-2 (design tokens crate) | `crates/lintel-tokens/**`, `themes/**`, `xtask/src/tokens.rs` | Other crates |
| WP-UIK-3 (message catalogue crate) | `crates/lintel-i18n/**`, `messages/**`, `xtask/src/i18n.rs` | `xtask/src/tokens.rs` |
| WP-UIK-4 (core) | `crates/lintel-scene/**`, `crates/lintel-core/**` | `lintel-widgets`, `lintel-shell`, `lintel-text` internals (it uses text through `TextMeasure`) |
| WP-UIK-5 (text and fonts) | `crates/lintel-text/**`, `fonts/**` | `lintel-core`, except the `TextMeasure` trait |
| WP-UIK-6 (CPU renderer and test harness) | `crates/lintel-render/src/{backend,choose,cpu,shadow}.rs`, `crates/lintel-test/**`, `tests/golden/**`, `scripts/goldens-docker.sh` | `lintel-core`, `lintel-widgets`, `crates/lintel-render/src/gpu/**` |
| WP-UIK-7 (Linux platform shell) | `crates/lintel-shell/src/{app,window,proxy,clipboard,ime,child}.rs` and `src/linux/**` | `lintel-core`, `src/windows/**` |
| WP-UIK-15 (Windows platform shell) | `crates/lintel-shell/src/windows/**`, `scripts/windows/**` | The shell's cross-platform files and `src/linux/**` |
| WP-UIK-8 (window chrome) | `lintel-widgets/src/{title_bar,window_buttons,window_menu,status_bar}.rs`, `assets/icons/window-*.svg` | Other widget modules, `lintel-shell` |
| WP-UIK-9 (form controls) | `lintel-widgets/src/{button,text_field,checkbox,radio,switch,dropdown,label,heading,card,badge,separator}.rs` | Chrome and menu modules |
| WP-UIK-10 (menus) | `lintel-widgets/src/{menu_model,app_menu,menu_bar,context_menu,shortcuts}.rs` | `title_bar.rs` |
| WP-UIK-11 (lists and navigation) | `lintel-widgets/src/{list,filter,tabs,sidebar,scroll}.rs` | |
| WP-UIK-12 (progress, log view and toasts) | `lintel-widgets/src/{progress,log_view,toast}.rs` | |
| WP-UIK-13 (dialogs and file picker) | `lintel-widgets/src/{dialog,file_picker}.rs`, `lintel-shell/src/dialog_window.rs` (new) | Other shell files |
| WP-UIK-14 (gallery, evidence and gates) | `apps/gallery/**`, `xtask/src/{shots,size}.rs`, `.github/workflows/**` | |
| WP-UIK-16 (Linux system appearance) | `lintel-shell/src/linux/appearance/**` | |
| WP-UIK-17 (GPU backend and parity checks) | `crates/lintel-render/src/gpu/**`, `crates/lintel-test/src/parity.rs`, the Docker image's Vulkan layer | The CPU backend, widgets and the shell |

`xtask/src/size.rs` was the scaffold's stub; WP-UIK-14 filled it (UIK-187).

## Finish lines in brief

- **WP-UIK-4 (core):** the `lintel-scene` display list; `App`, `Element`, `Task`, `Proxy`, widget ids and the state map; event routing, focus order and the focus ring; taffy layout with RTL mirroring; the AccessKit tree builder; `WindowControls`; a `Label` and a `Button` as reference widgets. Budget: rebuilding and laying out 500 widgets in 2 ms or less.
- **WP-UIK-5 (text and fonts):** `TextMeasure` over parley and fontique with the bundled fonts, shaping cache, line breaking, bidi, caret geometry and glyph runs into the scene. Budget: shaping 1,000 cached labels in 5 ms or less.
- **WP-UIK-6 (CPU renderer and test harness):** the CPU backend, the nine-slice shadow cache, backend choice with `auto`, `cpu` and `gpu` (the GPU arm stubbed), the `lintel-test` harness with `assert_png`, `assert_a11y` and `LINTEL_UPDATE_GOLDEN=1`, and the Docker golden runner.
- **WP-UIK-7 (Linux platform shell):** undecorated windows, the Wayland shadow margin, resize hit-testing, clipboard, IME, child windows, `Proxy` and `rfd` through the portal.
- **WP-UIK-15 (Windows platform shell):** Windows 10 1809 and 11 windows with our title bar, snap layouts, UIA, per-monitor DPI and Windows appearance, verified in the Windows 11 VM.
- **WP-UIK-17 (GPU backend and parity checks):** vello on wgpu, adapter choice, device-lost recovery, `assert_gpu_parity` and the lavapipe and WARP jobs.
- **WP-UIK-8 to WP-UIK-13:** the chrome, form controls, menus, lists and navigation, progress, log view and toasts, and dialogs and file picker, as listed in `SPEC.md` and `window-chrome.md`.
- **WP-UIK-14 (gallery, evidence and gates):** every widget on gallery pages in three themes and three locales, `xtask shots`, every gate live and the size budget set from measurement.
- **WP-UIK-16 (Linux system appearance):** a Rust port of the system-appearance sources (gsettings, kwinrc, xfconf and the portal).
- **WP-UIK-RIBBON-ABOUT (ribbon refinement, About window, wordmark header):** Folio's ribbon (pill tabs, File, the segmented switch, tooltips, fit to width, the floating folded panel), the toolkit's tooltip and segmented widgets, the `AboutDialog` and the lockup header. Owns `ribbon.rs`, `tooltip.rs`, `segmented.rs`, `lockup.rs`, `about.rs`, the gallery's ribbon, About and header code, and eight lines of `lintel-core` (`App::width_changed`). Decisions UIK-220 to UIK-229.

## The drive interface

Plan: `~/Documents/Liminal HQ/Remix builder/lintel-plans/DRIVE-INTERFACE.md`; how it works: `docs/drive.md`; decisions UIK-243 to UIK-251. Run order in the plan: D1 and D2, then D8 and D4, then D3 and D5, then D9 and D6, then D7.

| Package | Owns | Status |
| --- | --- | --- |
| WP-UIK-D1 (protocol and dispatcher) | `crates/lintel-drive/**` | Built |
| WP-UIK-D2 (core and Host seams) | additions to `crates/lintel-core/src/runtime.rs` and `crates/lintel-shell/src/child.rs` | Built |
| WP-UIK-D8 (query, assertions, batches) | `crates/lintel-drive/src/{query,assert,batch}.rs`; `clips_children` on `ScrollView` and `List` | Built; the hand-kept schema file `schema/drive-1.json` is not written |
| WP-UIK-D3 (harness adapter and scripts) | `crates/lintel-test/src/drive.rs`, `crates/lintel-test/tests/{drive,cards}.rs` | The adapter and tests built; recorded scripts (`run_script`, `expect_png`, `expect_a11y`, `tests/drive/*.json`) not built |
| WP-UIK-D4 (server in the shell) | `crates/lintel-shell/src/drive.rs`, `proxy.rs`, `app.rs` | Built |
| WP-UIK-D5 (headless runner) | `crates/lintel-shell/src/headless.rs` | Built; popups not supported there |
| WP-UIK-D9 (app-registered actions) | `crates/lintel-drive/src/{actions,schema}.rs`, the `ShellOptions::drive` field, `Host::as_any_mut`, `Harness::with_actions`, the gallery's `drive.rs` | Built |
| WP-UIK-D6 (MCP server) | `crates/lintel-mcp/**`, `docs/drive-mcp.md` | Built; the recorder writes requests, not `expect_png` steps |
| WP-UIK-D7 (CI and the compiled-out gate) | `xtask/src/size.rs`, workflows, `Makefile` | The size check built (`cargo xtask size --drive`); workflows and the Makefile target not written |

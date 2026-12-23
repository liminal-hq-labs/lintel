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

## Platen's gaps (WP-UIK-18 to WP-UIK-29)

The toolkit pieces the Platen scanning app needs, planned in [platen-gaps.md](platen-gaps.md), which holds each package's contract; decisions UIK-261 to UIK-273 and UIK-290 to UIK-295 (the last six for Platen's G18 to G22). These run under stricter rules than the waves above:

- **At most two builders at once** (UIK-271). Packages in one wave own disjoint files.
- **One package, one branch, one layer** of a stack of pull requests on `liminal-hq-labs/lintel`, merged into local `main` in layer order (UIK-262). See [platen-gaps.md](platen-gaps.md), "Pull requests and the stack", for the invariant and the publishing checklist.
- **Shared files** (`lintel-widgets/src/lib.rs`, the gallery's pages, `messages/en-CA.toml`, `SPEC.md`, the decision and progress logs) follow the table in [platen-gaps.md](platen-gaps.md), "Shared files and who edits them": WP-UIK-19 registers every planned module, page, section and catalogue marker once, and no later package edits `lib.rs`, `pages.rs`, `app.rs` or another package's section.

| Wave | Layer | Package | Branch | Needs merged first | Platen phase it unblocks |
| --- | --- | --- | --- | --- | --- |
| 1 | 1 | WP-UIK-18 (core input: click count, pointer position, cursors, label wrapping) | `feat/core-input` | — | P0 (wrapping), P2 polish |
| 1 | 2 | WP-UIK-19 (marquee model and the widget scaffold) | `feat/marquee-model` | — | P2, with 20 |
| 2 | 3 | WP-UIK-20 (image viewer and marquee layer) | `feat/image-view` | 18, 19 | P2, P5, P6 |
| 2 | 4 | WP-UIK-21 (live images) | `feat/live-images` | — | P2 at high resolution, P6 |
| 3 | 5 | WP-UIK-22 (icon buttons, canvas glyphs and the toolbar) | `feat/icon-buttons` | 19 | P2 tool strip, P1 icon switches |
| 3 | 6 | WP-UIK-23 (text field hints and errors, number field) | `feat/number-field` | 19 | P1, P4 |
| 4 | 7 | WP-UIK-24 (collapsible section and split pane) | `feat/section-split` | 18, 19 | P1, P0 polish |
| 4 | 8 | WP-UIK-25 (slider) | `feat/slider` | 18, 19, 22, 23 | P1, P6 |
| 5 | 9 | WP-UIK-26 (two-axis scrolling) | `feat/two-axis-scroll` | — | P2 strip, narrow windows |
| 5 | 10 | WP-UIK-27 (app catalogue hook and text adapter) | `feat/app-catalogue` | — | P0 |
| 6 | 11 | WP-UIK-28 (tile grid and strip) | `feat/tile-grid` | 22, 26 | P2 Items view, P7 |
| 6 | 12 | WP-UIK-29 (held input across focus loss, frame stamps) | `feat/held-input-stamps` | 22, 26 | P6 polish, P6's latency gate |

A builder whose stack parent (the previous layer) is not merged yet when it starts, because the two run in the same wave, still branches from local `main`; the orchestrator rebases it onto that layer before merging it.

| Package | Owns | Must not touch |
| --- | --- | --- |
| WP-UIK-18 (core input) | `crates/lintel-core/src/{widget,runtime,tree,event,lib}.rs` additions and a new `cursor.rs`; `crates/lintel-core/src/reference.rs` (`Label::wrap` only); `crates/lintel-shell/src/{app,child,headless}.rs` (cursor only); `crates/lintel-test/src/harness.rs`; `crates/lintel-test/tests/core_input.rs`; `tests/golden/widgets/label-wrap-*` | `lintel-shell`'s `Platform` trait, `src/linux/**`, `src/windows/**`, every widget module, the gallery |
| WP-UIK-19 (marquee model and scaffold) | `crates/lintel-widgets/src/marquee.rs`; `crates/lintel-widgets/src/lib.rs` (the registrations); stub files for the other planned modules; `apps/gallery/src/{pages,app}.rs`, `apps/gallery/src/view/{mod,canvas,inputs,layout}.rs` and the section stubs under `view/canvas/`, `view/inputs/`, `view/layout/`; `apps/gallery/tests/pages.rs`; `tests/golden/gallery/**` (one re-record); the markers in `messages/en-CA.toml` | `lintel-core`, `lintel-shell`, any existing widget module |
| WP-UIK-20 (image viewer) | `crates/lintel-widgets/src/image_view.rs`; `apps/gallery/src/view/canvas/image_view.rs`; `crates/lintel-test/tests/{image_view,image_view_budget}.rs`; `tests/golden/widgets/image_view-*`; `tests/golden/gallery/canvas*`; its keys in `messages/en-CA.toml`; a `make image-view-budget` target | `marquee.rs` (a needed change goes through the orchestrator), `lintel-core`, `lintel-scene`, `lintel-render` |
| WP-UIK-21 (live images) | `crates/lintel-scene/src/image.rs` and a new `crates/lintel-scene/src/live.rs`; `crates/lintel-render/src/cpu.rs` (image cache); `crates/lintel-render/src/gpu/translate.rs` (image cache); `crates/lintel-test/tests/live_image.rs`; a `make live-image-budget` target | `lintel-core`, `lintel-widgets`, the gallery |
| WP-UIK-22 (icon buttons and toolbar) | `crates/lintel-widgets/src/{button,segmented,toolbar}.rs`; `crates/lintel-widgets/src/shortcuts.rs` (`bind_hold` only); the `RibbonIcon` enum and glyph table in `ribbon.rs` (additions only); `assets/icons/<new glyphs>.svg`; `apps/gallery/src/view/canvas/toolbar.rs`; `crates/lintel-test/tests/icon_buttons.rs`; `tests/golden/widgets/{button-icon,segmented-icons,toolbar}-*`; `tests/golden/gallery/canvas*`; its keys | `text_field.rs`, the inputs page, the rest of `ribbon.rs` |
| WP-UIK-23 (number field) | `crates/lintel-widgets/src/{text_field,number_field}.rs`; `apps/gallery/src/view/inputs/number_field.rs`; `crates/lintel-test/tests/number_field.rs`; `tests/golden/widgets/{number_field,text_field-hint,text_field-error}-*`; `tests/golden/gallery/inputs*`; its keys | `button.rs`, `segmented.rs`, the canvas page |
| WP-UIK-24 (section and split) | `crates/lintel-widgets/src/{section,split}.rs`; `apps/gallery/src/view/layout/section_split.rs`; `crates/lintel-test/tests/section_split.rs`; `tests/golden/widgets/{section,split}-*`; `tests/golden/gallery/layout*`; its keys | `slider.rs`, the inputs page |
| WP-UIK-25 (slider) | `crates/lintel-widgets/src/slider.rs`; `apps/gallery/src/view/inputs/slider.rs`; `crates/lintel-test/tests/slider.rs`; `tests/golden/widgets/slider-*`; `tests/golden/gallery/inputs*`; its keys | `number_field.rs` (uses it), the layout page |
| WP-UIK-26 (two-axis scrolling) | `crates/lintel-core/src/{state,tree,widget,runtime,layout}.rs` (scroll additions only); `crates/lintel-widgets/src/scroll.rs`; `apps/gallery/src/view/layout/scroll.rs`; `crates/lintel-test/tests/scroll_axis.rs`; `tests/golden/widgets/scroll-{horizontal,both}-*`; `tests/golden/gallery/layout*` | `crates/lintel-i18n/**`, `crates/lintel-text/**` |
| WP-UIK-27 (app catalogue and text adapter) | `crates/lintel-i18n/**`; `crates/lintel-text/src/shell.rs` and its registration in `lintel-text/src/lib.rs`; `crates/lintel-test/src/text.rs`; `apps/gallery/src/text.rs`; `xtask/src/i18n.rs` | `lintel-core`, `lintel-widgets`, the gallery's pages |
| WP-UIK-28 (tile grid) | `crates/lintel-widgets/src/tile_grid.rs`; `apps/gallery/src/view/canvas/tile_grid.rs`; `crates/lintel-test/tests/tile_grid.rs`; `tests/golden/widgets/tile_grid-*`; `tests/golden/gallery/canvas*`; its keys | `list.rs`, `scroll.rs`, `lintel-core` |
| WP-UIK-29 (held input, frame stamps) | `crates/lintel-core/src/{runtime,app}.rs` (the releases on focus loss and `frame_stamp` only); `crates/lintel-shell/src/{app,child,headless}.rs` (`Host::frame_stamp` and the stamp at the `record_frame` sites only); `crates/lintel-drive/src/{log,protocol,dispatch,batch}.rs` (the stamp, `now_us`, `frames_since`, `stamp_at_least`); `crates/lintel-test/src/{drive,harness}.rs` (recording on idle, `render_frames`); `crates/lintel-test/tests/{held_input,frame_stamps}.rs`; `docs/drive.md` (the new condition) | every widget module, the gallery, `lintel-scene`, `lintel-render`, the `Platform` trait |

Every package also adds its own `docs/decisions.md` rows and `docs/progress.md` entry, rewrites its own bullet in `SPEC.md` ("Platen's additions") and edits its own section of the relevant topic doc (`docs/lists.md` for the tile grid and scrolling, `docs/accessibility.md` for new roles, `docs/gallery.md` for the new pages).

### Rules for every Platen-gap builder

Paste this above the package's brief.

```text
You are a builder for Lintel, the Rust UI toolkit (/home/scott/source/liminal-hq-labs/lintel). Read AGENTS.md, CLAUDE.md, SPEC.md, docs/architecture.md, docs/testing.md, docs/accessibility.md, docs/i18n.md, docs/theming.md, docs/platen-gaps.md (your package's section and "Shared files and who edits them") and your package's entry in docs/work-packages.md first. Study a widget like yours before writing (picture.rs, scroll.rs, list.rs, text_field.rs, tabs.rs) and how its tests and goldens are made (crates/lintel-test/tests/).
Worktree: git -C /home/scott/source/liminal-hq-labs/lintel worktree add ~/source/worktrees/lintel/<topic> -b <branch> main. Never touch the main checkout otherwise, and never use or change the spike worktrees.
Build exactly your package, to the contract in docs/platen-gaps.md. Where the contract is wrong or cannot be built as written, take the nearest default, record it as a UIK row (Assumed) and report it as "OWNER DECISION: question | default taken | where to swap". A change to lintel-shell's Platform trait goes through the orchestrator: stop and report instead.
Rules: Canadian English; tabs; the SPDX header on every source, script, TOML and SVG file; no hard-wrapped markdown; every visible string from the catalogue (UiText, keys under your widget's marker in messages/en-CA.toml, each with a "# translator:" note); theme roles, never hex values; no new dependency without an OWNER DECISION line. Update SPEC.md (your bullet), docs/decisions.md (next free UIK-n), docs/progress.md and your topic doc in the same branch.
Commits: clean for a pull request. One logical commit per concern (core change, widget, tests and goldens, gallery section, docs), no work-in-progress or fix-up commits. Conventional Commits, body in markdown with bold labels, hard-wrapped at 72, written to a file with a single-quoted heredoc and committed with git commit -F. Stage explicit paths; never git add -A or commit -a. Trailer: Co-Authored-By: <your model, for example Claude Sonnet 5.5> <noreply@anthropic.com>. Never push, tag, open a pull request or merge; leave the branch for the orchestrator.
Tests: cap them, (ulimit -v 4000000; timeout 300 cargo nextest run --workspace --locked). Make goldens with LINTEL_UPDATE_GOLDEN=1 inside Docker (scripts/goldens-docker.sh --update) so the bytes are the CI image's, and say which existing goldens changed and why (the brief says which may). Run make validate before reporting and paste its tail. Small scratch files only in /tmp; build output stays in target/.
Evidence: ~/Documents/Liminal HQ/Rust UI toolkit/<package>/ with screenshots (gallery under Xvfb with LINTEL_RENDERER=cpu, or harness frames) and a README saying what each shows and what it does not verify.
Pull request text: write ~/Documents/Liminal HQ/Rust UI toolkit/<package>/PR.md by AGENTS.md's rules: a title (capitalized, imperative, about 70 characters, no Conventional Commit prefix), "## Summary" with flat bullets that open with a bold lead-in, "## Test plan" with - [x] and - [ ] items naming the commands run, then what was not verified, and a line "Stack parent: <branch>".
Report (under 40 lines): branch, commits, what was built, tests and gates run with results, budgets measured against the brief, goldens that changed, not verified, OWNER DECISION lines.
```

### WP-UIK-18 — Core input: click count, pointer position, cursors, label wrapping

- **Finish line.** `EventCx::click_count`, `EventCx::pointer`, `Widget::cursor` with `CursorShape` and `CursorCx`, `Runtime::cursor`, `Host::cursor` applied by the shell, `Harness::{cursor, double_click, drag, press_button}`, `Bounds::min_content` and `Label::wrap`, as in [platen-gaps.md](platen-gaps.md) section 1, with no existing golden changed.
- **Files owned / must not touch.** See the ownership table.
- **Budget.** `make budget` still under 2 ms; cursor recomputation adds under 20 µs per pointer event with 500 widgets.
- **Tests.** Core unit tests for the count, the accessor and the cursor chain; `crates/lintel-test/tests/core_input.rs`; `widgets/label-wrap-*` goldens (1x, 2x, en-XA, ar-XB); a narrow-window test that a wrapped label keeps the title bar's buttons inside the window; `make goldens` with nothing else changed.
- **Evidence.** `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-18/`: the wrapping goldens and a note of the cursor trace from the harness.
- **Stack.** Layer 1, branch `feat/core-input`, parent `main`.

```text
Package: WP-UIK-18 — Core input: click count, pointer position, cursors, label wrapping. Worktree ~/source/worktrees/lintel/core-input, branch feat/core-input from main. Stack layer 1; stack parent: main.
Goal: the four core additions of docs/platen-gaps.md section 1, additive only, so no existing golden changes.
1. Click count: count presses of one button on one widget within 500 ms and 6 logical px on the runtime's clock (move the title bar's DOUBLE_CLICK and DOUBLE_CLICK_SLOP values to core constants; do not edit title_bar.rs). EventCx::click_count() is valid during PointerDown, PointerUp and Click.
2. EventCx::pointer(): the last pointer position, None after PointerLeft.
3. Cursors: CursorShape (core, new cursor.rs), Widget::cursor(&self, &CursorCx, Point) -> Option<CursorShape> with a None default, the chain (pressed widget first, else innermost under the pointer then ancestors), Runtime::cursor(). In lintel-shell: Host::cursor() with a Default default, implemented for core's Runtime; app.rs maps CursorShape to winit CursorIcon and calls set_cursor only on change, after the resize-edge check (edges still win). headless.rs records it. Do not change the Platform trait or anything under src/linux or src/windows.
4. Wrapping: Bounds gains min_content (set in tree.rs's measure function when taffy asks for min-content width); Label::wrap(bool) answers min-content with its longest unbreakable run and wraps at the width it is given. Fix Bounds struct literals with ..Bounds::default().
Harness: Harness::cursor(), double_click(x, y), drag(from, to, steps), press_button(x, y, PointerButton).
Tests: as the entry says; cover single, double, triple, too slow, too far, other button, other widget; cursor capture during a drag; Space held changing a widget's cursor (a test widget); a wrapped en-XA label in a 240 px column.
Docs: SPEC.md (your bullet under "Platen's additions"; add the new interfaces to "Interfaces"), UIK rows, progress entry, docs/accessibility.md untouched unless roles change.
Budget: make budget under 2 ms.
Report as the rules say.
```

### WP-UIK-19 — Marquee model and the widget scaffold

- **Finish line.** `lintel_widgets::marquee` as in [platen-gaps.md](platen-gaps.md) section 2 with unit and property tests; and, as its own first commit, the scaffold: every planned module registered in `lib.rs` (stub files with a doc comment), the Canvas, Inputs and Layout gallery pages with one empty section file each, their model fields and messages, their page tests, the catalogue markers, and every gallery golden re-recorded once.
- **Budget.** `hit` over 50 marquees under 20 µs (a release test); the scaffold adds nothing measurable to the binary.
- **Tests.** Unit tests per function; property tests with a small hand-written generator (no new dependency); the new gallery pages' goldens at 1x, 2x, en-XA and ar-XB with their accessibility trees; every other gallery golden changes only by the sidebar's three new rows (say so in the report, with one before-and-after pair in the evidence).
- **Evidence.** `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-19/`: a gallery page before and after the scaffold, the three empty pages, and the property-test counts.
- **Stack.** Layer 2, branch `feat/marquee-model`, parent `feat/core-input` (it runs beside WP-UIK-18, so it starts from `main` and is rebased by the orchestrator).

```text
Package: WP-UIK-19 — Marquee model and the widget scaffold. Worktree ~/source/worktrees/lintel/marquee-model, branch feat/marquee-model from main. Stack layer 2; stack parent: feat/core-input (you run beside it; start from main, the orchestrator rebases).
Commit 1 (chore, the scaffold): register image_view, marquee, number_field, section, slider, split, tile_grid and toolbar in crates/lintel-widgets/src/lib.rs, each a stub file with its header and a one-line module doc. In apps/gallery add the Canvas, Inputs and Layout pages (pages.rs, the sidebar strings in messages/en-CA.toml under gallery.page.*), view/canvas.rs, view/inputs.rs, view/layout.rs composing section files view/canvas/{toolbar,image_view,tile_grid}.rs, view/inputs/{number_field,slider}.rs, view/layout/{section_split,scroll}.rs, each returning an empty column with a heading, and in app.rs one model field and one message variant per section that forwards to the section's own update(). Add the pages to apps/gallery/tests/pages.rs (1x, 2x, a11y, en-XA, ar-XB). Add the catalogue marker blocks in messages/en-CA.toml, one per widget (# --- image_view --- and a second comment line), in the widget section of the file. Re-record the gallery goldens in Docker; nothing but the sidebar may change on the existing pages.
Commit 2 onward (feat): crates/lintel-widgets/src/marquee.rs exactly as docs/platen-gaps.md section 2: MarqueeId, MarqueeRect (centre, size, angle in degrees clockwise), Marquee, Quarter, MarqueeRules, Handle, Hit, hit(), Drag (begin, create, update, commit), Nudge, nudge(), constrain(), handle_direction(). Pure functions, no painting, nothing from WP-UIK-18. Keep turned rectangles inside bounds by moving before shrinking; resize in the rectangle's own frame; Shift keeps proportions, Alt resizes from the centre; rotation snaps every rotate_snap degrees with Shift and catches 0/90/180/270 within 2 degrees always.
Tests: unit tests per function and property tests (hand-written generator, fixed seed, no new crate) as the entry says; a release-mode timing test for hit().
Docs: SPEC.md bullet, docs/gallery.md (the three pages), UIK rows, progress.
Report as the rules say, including the list of gallery goldens re-recorded.
```

### WP-UIK-20 — Image viewer and marquee layer

- **Finish line.** `ImageView` as in [platen-gaps.md](platen-gaps.md) section 3: zoom, pan, picture with ready rows and scan line, marquees (draw, move, resize, rotate, multi-select, keys, double-click, context, cursors), dim outside, per-region overlays as independent layers (drawing order, `opacity`, each cached on its own; UIK-290), scroll indicators, accessibility; the Canvas page's image viewer section; a drive-interface drag test.
- **Budget.** Handle-drag frame p95 8 ms and new-picture frame p95 16 ms (1 MP picture, 50 marquees, 1280 × 800 1x, CPU fast mode) in `make image-view-budget`; Platen's live case, three 512 × 512 overlays with one replaced by a new plain `Image` every frame while another marquee is dragged, p95 8 ms (report the maximum too: until WP-UIK-21's cache change lands, the 256-entry clear can show there); gallery binary growth under 150 KB (`cargo xtask size --report` before and after).
- **Tests.** As section 3 lists, in `crates/lintel-test/tests/image_view.rs`; goldens `widgets/image_view-*` (1x, 2x, en-XA, ar-XB, afterglow-light) and the accessibility golden; the Canvas page goldens.
- **Evidence.** `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-20/`: the Canvas page under Xvfb (CPU) at fit and at 400%, a turned marquee mid-drag, the overlay, ar-XB, the budget output.
- **Stack.** Layer 3, branch `feat/image-view`, parent `feat/marquee-model`.

```text
Package: WP-UIK-20 — Image viewer and marquee layer. Worktree ~/source/worktrees/lintel/image-view, branch feat/image-view from main after WP-UIK-18 and WP-UIK-19 are merged. Stack layer 3; stack parent: feat/marquee-model.
Goal: lintel_widgets::image_view::ImageView exactly as docs/platen-gaps.md section 3 (contract, behaviour, keyboard table, accessibility, per-region overlays). Overlays are independent layers: RegionOverlay { image, place, clip, opacity } with RegionOverlay::new(image, place); drawn over the picture and under the marquees in the order given; opacity below 1.0 wraps that overlay in PaintCx::push_layer(opacity); each overlay's image is prepared on its own, so replacing one leaves the others cached (prove it with the CPU backend's cache count in a test). Use marquee.rs for every piece of geometry; if it lacks something, report it rather than editing it. Use EventCx::click_count, EventCx::pointer and Widget::cursor from WP-UIK-18.
Painting: clip to the box; surround surface.app (dark) or surface.panel (light); content in surface.glass with a border.default hairline; picture via PaintCx::image_with (Nearest above nearest_above, default 4.0); rows_ready clips the picture, scan_line draws a 2 px accent.accent line; overlays clipped to their marquee's outline path; dim outside = black fill at the opacity over the content, then glass, picture and overlays again under each marquee's outline clip; outlines as a light line over a dark line, inactive dashed (segments in one path), active solid accent with 10 px handles (24 px hit area) and a rotate handle on a 20 px stem when rules.rotatable; the chip at the top start corner in the reading direction.
Drag state lives in the widget's state (core state map); send Changing during and Changed or Create once on release; Escape sends Cancelled and restores. Escape is consumed only during a drag.
Strings: "Selections" and anything built in under image_view.* in messages/en-CA.toml, under the marker.
Gallery: fill apps/gallery/src/view/canvas/image_view.rs only: a picture computed in code (no binary asset), three marquees (one turned, one locked), a dim switch, zoom buttons using View::step and Zoom::Fit, and a readout label.
Tests, goldens, budget and drive test: as the entry says. Add a make image-view-budget target modelled on lists-budget.
Docs: SPEC.md bullet, docs/accessibility.md (the viewer's roles), docs/gallery.md (the section), UIK rows, progress.
Report as the rules say.
```

### WP-UIK-21 — Live images

- **Finish line.** `LiveImage` and `LiveTag` as in [platen-gaps.md](platen-gaps.md) section 4, with `resize` and a spare buffer so a steady stream of writes allocates nothing (UIK-291); the CPU backend prepares only changed bands (byte-identical to a full prepare) and holds one entry per live image; the GPU backend redraws correctly with a whole upload; plain images keep their key, and their entries not drawn for 120 renders are dropped before the limit.
- **Budget.** Prepare step p95 4 ms for 64 new rows of a 1 MP picture drawn smaller than itself (`make live-image-budget`); a 512 × 512 live image rewritten whole 300 times: write plus prepare p95 2 ms and no allocation inside `write_rect` or the prepare step after the first two writes (a counting `GlobalAlloc` in the test file); no new dependency.
- **Tests.** Scene unit tests (band downscale equals full, history overflow, copy on write, the spare buffer reused, `resize` keeping the id); render tests in `crates/lintel-test/tests/live_image.rs` (eight bands equal one build on the golden backend; a touched-rows counter; one cache entry after 300 replacements; stale plain entries dropped; GPU parity where `LINTEL_GPU_PARITY=1` runs); no golden changes.
- **Evidence.** `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-21/`: the budget output, and frames of a picture filling in band by band.
- **Stack.** Layer 4, branch `feat/live-images`, parent `feat/image-view` (runs beside WP-UIK-20; starts from `main`).

```text
Package: WP-UIK-21 — Live images. Worktree ~/source/worktrees/lintel/live-images, branch feat/live-images from main. Stack layer 4; stack parent: feat/image-view (you run beside it; start from main, the orchestrator rebases).
Goal: docs/platen-gaps.md section 4. In lintel-scene: LiveImage (new live.rs, re-exported from image.rs) with a never-reused u64 id, generation, a 32-generation history of changed row bands, write_rows, write_rect, image() returning an Image that carries a LiveTag; resize(width, height, fill) keeping the id and reusing a buffer that fits; one spare buffer, switched to when the current one is shared and the spare is not (Arc::get_mut), with the copy skipped for a whole-image write; Image::live(); Image::downscaled_rows(width, height, rows, into) sharing downscaled()'s integer code so a band is byte for byte the full result. Pixels copy on write.
In lintel-render: key live images by (id, drawn size) in cpu.rs; on a newer generation, re-prepare only the output rows the changed bands reach (1:1 copy or downscaled_rows), else (history too old, size changed) prepare whole; update the entry in place (Arc::get_mut on the cached pixmap) rather than adding one. For plain images keep the address key but drop entries not drawn in the last 120 renders before the 256 limit clears everything. In gpu/translate.rs key by id and upload whole on a new generation; write in a comment and in the docs that vello's image API offers no partial upload, and check that claim against the vendored vello version, reporting what you found. Plain images keep their current cache key and behaviour.
Do not touch lintel-core, lintel-widgets or the gallery.
Tests, budget (make live-image-budget): as the entry says. No golden may change.
Docs: SPEC.md bullet and the "Pictures" paragraph in docs/architecture.md, UIK rows, progress.
Report as the rules say.
```

### WP-UIK-22 — Icon buttons, canvas glyphs and the toolbar

- **Finish line.** `Button::icon`, `icon_only`, `toggled`, `on_hold` (pointer and Space, repeats ignored); `Shortcuts::bind_hold`; `segmented_icons`; `toolbar` with one Tab stop and arrow movement; fifteen new glyphs with SVG masters, as in [platen-gaps.md](platen-gaps.md) section 8; the Canvas page's toolbar section.
- **Budget.** Gallery binary growth under 40 KB.
- **Tests.** `crates/lintel-test/tests/icon_buttons.rs` (variants and states, toggled state in the tree, toolbar Tab and arrows with a segmented control inside, right to left, `on_hold` by pointer and by Space with repeats, `bind_hold` and no hold in a focused text field); goldens `widgets/{button-icon,segmented-icons,toolbar}-*`; glyphs at 16 px in all four themes; existing button and segmented goldens unchanged.
- **Evidence.** `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-22/`: the glyph sheet in light and dark, the toolbar LTR and ar-XB.
- **Stack.** Layer 5, branch `feat/icon-buttons`, parent `feat/live-images`.

```text
Package: WP-UIK-22 — Icon buttons, canvas glyphs and the toolbar. Worktree ~/source/worktrees/lintel/icon-buttons, branch feat/icon-buttons from main after WP-UIK-19 is merged. Stack layer 5; stack parent: feat/live-images.
Goal: docs/platen-gaps.md section 8. Button::icon(RibbonIcon) (16 px glyph before the label, tinted with it), Button::icon_only(RibbonIcon) (28 px square, the label is the accessible name and the tooltip's name), Button::toggled(Option<bool>) (pressed state in the tree and drawn as the segmented control's selected fill); Button::on_hold(start, end) (start on a pointer or Space press, end on release, pointer leave while pressed or focus loss, pressed look meanwhile; key releases already arrive as WidgetEvent::Key with pressed false; ignore repeat presses; Enter clicks, it does not hold); Shortcuts::bind_hold(shortcut, start, end) in shortcuts.rs, run by ShortcutHost (start on the first unconsumed press, end on that key's release whatever the modifiers, repeats ignored; touch nothing else in shortcuts.rs). Window focus loss is WP-UIK-29's, not yours; segmented_icons(label, [(icon, name)], selected, on_select) in segmented.rs; toolbar(label, groups) in toolbar.rs: hairlines between groups, a Toolbar node, one Tab stop that remembers its last control, Left/Right (swapped in RTL), Home, End among enabled controls, leaving Left/Right to a child that uses them until it reaches its end.
Glyphs, added to RibbonIcon and its table only (no other ribbon.rs change), each with an SVG master in assets/icons/ in the existing 16 px, 1.25 stroke, round-cap style and its header: ZoomIn, ZoomOut, ZoomFit, ZoomSelection, RotateLeft, RotateRight, Add, Duplicate, Remove, Detect, Refresh, Portrait, Landscape, Reset, Tick. None of these mirrors in RTL.
Gallery: fill apps/gallery/src/view/canvas/toolbar.rs only, shaped like Platen's tool strip (View segmented, Detect, Add toggle, Duplicate, Remove, Rotate left and right, Zoom out, a zoom dropdown, Zoom in, Zoom to selection).
Tests and budget: as the entry says.
Docs: SPEC.md bullet, docs/accessibility.md (Toolbar, toggle buttons), UIK rows, progress.
Report as the rules say.
```

### WP-UIK-23 — Text field hints and errors, number field

- **Finish line.** `TextField::{hint, error, suffix, draft, on_commit, spin}` and `NumberField`, as in [platen-gaps.md](platen-gaps.md) section 5; the Inputs page's number field section.
- **Budget.** Key to committed value under 1 ms (harness timing); binary growth under 40 KB.
- **Tests.** `crates/lintel-test/tests/number_field.rs` as section 5 lists; goldens `widgets/number_field-*`, `widgets/text_field-hint-*`, `widgets/text_field-error-*`; every existing text field golden unchanged.
- **Evidence.** `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-23/`: the Inputs page section in en-CA, en-XA and ar-XB; the accessibility dump of a number field.
- **Stack.** Layer 6, branch `feat/number-field`, parent `feat/icon-buttons` (runs beside WP-UIK-22; starts from `main`).

```text
Package: WP-UIK-23 — Text field hints and errors, number field. Worktree ~/source/worktrees/lintel/number-field, branch feat/number-field from main after WP-UIK-19 is merged. Stack layer 6; stack parent: feat/icon-buttons (you run beside it; start from main, the orchestrator rebases).
Goal: docs/platen-gaps.md section 5. TextField gains hint (muted, under the field, also its description), error (LabelTone::Error colour, under it, invalid, its description), suffix (a unit inside the end), draft (keeps typed text while focused; dropped on a new app value, on commit and on Escape), on_commit(Fn(String)) (Enter or blur), spin(SpinValue) (SpinButton role with numeric value, min, max, step). The existing description stays assistive-only; no existing golden may change.
NumberField in number_field.rs: a TextField in draft mode with the unit and spin semantics, two 16 px steppers at the end (start in RTL), named "Increase {label}" and "Decrease {label}" from number_field.* keys, not Tab stops. Up/Down step, Shift and Page keys big step, Home/End to the range when it exists, Enter commits, Escape drops the draft, the wheel steps only while focused. Commit: parse ASCII digits with "." (also accept ","), clamp, snap if asked, round to decimals, on_commit(f64); unparseable text restores and sends nothing. SetValue from assistive technology commits.
Gallery: fill apps/gallery/src/view/inputs/number_field.rs only (resolution in dpi, millimetres with one decimal, one with an error, one disabled).
Tests and budget: as the entry says.
Docs: SPEC.md bullet, docs/accessibility.md (SpinButton), UIK rows, progress.
Report as the rules say.
```

### WP-UIK-24 — Collapsible section and split pane

- **Finish line.** `section` and `split` as in [platen-gaps.md](platen-gaps.md) section 6; the Layout page's section-and-split section with a wrapping hint (`Label::wrap`).
- **Budget.** A divider drag frame within 8 ms at 1280 × 800 1x CPU.
- **Tests.** `crates/lintel-test/tests/section_split.rs`; goldens `widgets/section-*` and `widgets/split-*` (1x, 2x, en-XA, ar-XB) and accessibility goldens.
- **Evidence.** `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-24/`: the Layout page with sections open and closed and the divider moved, LTR and ar-XB.
- **Stack.** Layer 7, branch `feat/section-split`, parent `feat/number-field`.

```text
Package: WP-UIK-24 — Collapsible section and split pane. Worktree ~/source/worktrees/lintel/section-split, branch feat/section-split from main after WP-UIK-18 and WP-UIK-19 are merged. Stack layer 7; stack parent: feat/number-field.
Goal: docs/platen-gaps.md section 6.
Section (section.rs): section(title, open, on_toggle, body) with trailing(element), leading(element), summary(text) (one muted line under the title while closed) and description(text); 32 px heading row, ui-semibold title, a 12 px chevron at the start (end-pointing closed, down open, mirrored in RTL); the heading is a Button node with expanded and controls; Enter and Space toggle; a click on the row except the trailing element toggles; the body is a Group named by the title; no animation.
Split (split.rs): split(label, first, second, position, on_resize) with limits, default_position, collapsed and step; horizontal, first child at the start side; 1 px border.subtle divider with a 6 px hit area and the ResizeColumn cursor (Widget::cursor from WP-UIK-18); drag sends clamped widths; double-click (EventCx::click_count) restores the default; the divider is a Tab stop and a Splitter node with a numeric value; Left/Right by step (Shift 64 px; swapped in RTL), Home/End to the limits.
Gallery: fill apps/gallery/src/view/layout/section_split.rs only: a split with a settings-like column of three sections (one with a trailing switch) and a wrapping hint (Label::wrap) beside a placeholder pane.
Tests and budget: as the entry says.
Docs: SPEC.md bullet, docs/accessibility.md (Splitter, expanded), UIK rows, progress.
Report as the rules say.
```

### WP-UIK-25 — Slider

- **Finish line.** `Slider` and `slider_with_field` as in [platen-gaps.md](platen-gaps.md) section 7, including `on_change` while dragging and one `on_commit` on release, double-click and Escape through both, `marker`, `label_inline` with its label-above fallback, and the trailing slot (UIK-293); the Inputs page's slider section.
- **Budget.** A drag frame within 8 ms at 1280 × 800 1x CPU; binary growth under 30 KB.
- **Tests.** `crates/lintel-test/tests/slider.rs` (also: the change and commit sequence of a drag, double-click and Escape, the marker in the description, both inline-label forms in one 340 px column); goldens `widgets/slider-*` (rest, focused, ticks with labels, centre detent, marker, disabled, invalid, the pair, the one-row form with a reset button in en-CA and its label-above fallback in en-XA, ar-XB) and accessibility goldens.
- **Evidence.** `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-25/`: the slider section LTR and ar-XB, and the pair mid-drag.
- **Stack.** Layer 8, branch `feat/slider`, parent `feat/section-split` (runs beside WP-UIK-24; starts from `main`).

```text
Package: WP-UIK-25 — Slider. Worktree ~/source/worktrees/lintel/slider, branch feat/slider from main after WP-UIK-18, WP-UIK-19, WP-UIK-22 and WP-UIK-23 are merged. Stack layer 8; stack parent: feat/section-split (you run beside it; start from main, the orchestrator rebases).
Goal: docs/platen-gaps.md section 7. Slider::new(label, value, min, max) with step, big_step, ticks (marks with optional labels under them), detent (catch within 2 px while dragging; the fill starts there), reset_to (double-click via EventCx::click_count, sent through on_change and on_commit), marker(value, name) (a 2 x 8 px text.muted mark under the thumb, its name in the description, no detent), label_inline(width) (the slider draws its label before the track when its one-line width fits in width, else on a line above; chosen in the leaf's measure from the width layout gives, like Label::wrap), value_text, invalid, on_change (every value passed while dragging, at most once a frame, and on keys), on_commit (once on release, and on keys and wheel steps); Escape mid-drag restores the value through both. 4 px border.default track, accent.accent fill, 14 px thumb; minimum at the start side, mirrored in RTL. Keys: Left/Down down, Right/Up up (Left/Right swapped in RTL), Page keys, Home, End; wheel only while focused; a press on the track moves the thumb there and starts a drag; Grab/Grabbing cursor on the thumb. Slider role with numeric value, min, max, step and value text.
slider_with_field(slider, number_field, trailing: Option<Element>): one row, the field after the slider, then the trailing element (a reset icon button), aligned to the track's row in both label forms, both showing the app's value.
Gallery: fill apps/gallery/src/view/inputs/slider.rs only (brightness -100 to 100 in the one-row form: label_inline(96.0), a field, a centre detent, a marker at 12 named "Auto", and Button::icon_only(RibbonIcon::Reset) as the trailing element; gamma 0.5 to 3.0 step 0.1; quality 1 to 100).
Tests and budget: as the entry says.
Docs: SPEC.md bullet, docs/accessibility.md (Slider), UIK rows, progress.
Report as the rules say.
```

### WP-UIK-26 — Two-axis scrolling

- **Finish line.** `ScrollAxis`, `scroll_view_axis`, core's second offset and widths, as in [platen-gaps.md](platen-gaps.md) section 9, with `scroll_view` unchanged; the Layout page's scroll section.
- **Budget.** A wheel step within 8 ms over a strip of 200 tiles; `make budget` and `make lists-budget` unchanged within noise.
- **Tests.** Core unit tests; `crates/lintel-test/tests/scroll_axis.rs`; goldens `widgets/scroll-horizontal-*` and `widgets/scroll-both-*` (LTR, ar-XB); every existing scroll and list golden unchanged.
- **Evidence.** `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-26/`: the horizontal view at start and scrolled, LTR and ar-XB.
- **Stack.** Layer 9, branch `feat/two-axis-scroll`, parent `feat/slider`.

```text
Package: WP-UIK-26 — Two-axis scrolling. Worktree ~/source/worktrees/lintel/two-axis-scroll, branch feat/two-axis-scroll from main. Stack layer 9; stack parent: feat/slider.
Goal: docs/platen-gaps.md section 9. In lintel-core: ScrollAxis; ScrollState.offset_x; ScrollInfo.viewport_width and content_width; Widget::scroll_axis() defaulting to Vertical (scrolls() keeps its meaning); EventCx::scroll_by_x; the layout lets a horizontal scroller's child be wider than it; keep-in-view on both axes. In scroll.rs: scroll_view unchanged; scroll_view_axis(label, axis, child) with Shift+wheel and horizontal deltas scrolling sideways, Left/Right when unused inside, a draggable thumb along the bottom edge, and right to left starting at the end of the content.
Gallery: fill apps/gallery/src/view/layout/scroll.rs only (a wide row of cards).
No existing golden may change; run make budget and make lists-budget before and after.
Docs: SPEC.md bullet, docs/lists.md (the scroll view), UIK rows, progress.
Report as the rules say.
```

### WP-UIK-27 — App catalogue hook and text adapter

- **Finish line.** `lintel_i18n::build::compile_app`, `lintel_i18n::register`, `lintel_i18n::check::check_app`, and `lintel_text::shell::ShellText` used by the harness and the gallery, as in [platen-gaps.md](platen-gaps.md) section 10, with Lintel's own catalogue built by the same moved code.
- **Budget.** No new dependency; build time of `lintel-i18n` within 10% of today's.
- **Tests.** A fixture app catalogue in `crates/lintel-i18n/tests/` (keys resolve, pseudo-locales, duplicate key fails, planted literal found); every golden unchanged after the adapter moves; `cargo xtask check-i18n` still passes.
- **Evidence.** `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-27/`: a README with the fixture's generated keys and the test output.
- **Stack.** Layer 10, branch `feat/app-catalogue`, parent `feat/two-axis-scroll` (runs beside WP-UIK-26; starts from `main`).

```text
Package: WP-UIK-27 — App catalogue hook and text adapter. Worktree ~/source/worktrees/lintel/app-catalogue, branch feat/app-catalogue from main. Stack layer 10; stack parent: feat/two-axis-scroll (you run beside it; start from main, the orchestrator rebases).
Goal: docs/platen-gaps.md section 10. Read crates/lintel-i18n/build.rs and shared/catalogue.rs, and how Remix Builder copies them (/home/scott/source/liminal-hq-labs/remix-builder/apps/remix-app/build.rs, read only). Move the catalogue compiler behind a build feature as lintel_i18n::build::compile_app(messages_dir, out_dir) (msg:: constants and an embedded table, en-XA and ar-XB generated) and make Lintel's own build script call the same code. Add lintel_i18n::register(catalogue) so t() and tn() look up an app's table and then Lintel's; a key that duplicates a Lintel key is a build error. Add lintel_i18n::check::check_app(root), the library form of cargo xtask check-i18n, and make the xtask use it.
Move the harness's SharedText into lintel_text::shell::ShellText (it measures and draws glyph runs with the bundled fonts) and make crates/lintel-test/src/text.rs and apps/gallery/src/text.rs use it, retiring UIK-186's two copies; lintel-text must stay free of platform dependencies.
Tests and budget: as the entry says. No golden may change.
Docs: SPEC.md bullet, docs/i18n.md (the app hook), docs/gallery.md (Known gaps), UIK rows, progress.
Report as the rules say.
```

### WP-UIK-28 — Tile grid and strip

- **Finish line.** `TileGrid` in `Wrap` and `Strip` layouts as in [platen-gaps.md](platen-gaps.md) section 11; the Canvas page's tile section.
- **Budget.** A key step within 8 ms over 200 tiles with pictures at 1280 × 800 1x CPU; binary growth under 60 KB.
- **Tests.** `crates/lintel-test/tests/tile_grid.rs`; goldens `widgets/tile_grid-*` (zero, one, five tiles; strip with overflow; hover with actions; en-XA; ar-XB) and accessibility goldens.
- **Evidence.** `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-28/`: the wrap and strip layouts, a reorder mid-drag, ar-XB.
- **Stack.** Layer 11, branch `feat/tile-grid`, parent `feat/app-catalogue`.

```text
Package: WP-UIK-28 — Tile grid and strip. Worktree ~/source/worktrees/lintel/tile-grid, branch feat/tile-grid from main after WP-UIK-22 and WP-UIK-26 are merged. Stack layer 11; stack parent: feat/app-catalogue.
Goal: docs/platen-gaps.md section 11. TileGrid::new(label, layout, tiles) like List: one widget draws, scrolls and describes every tile, one Tab stop, the list's Selection type. Wrap lays columns out like wrap_grid inside the surrounding scroll view; Strip is one row inside scroll_view_axis(Horizontal) and keeps the highlighted tile in view. Keys: arrows in two dimensions (strip: Left/Right only; swapped in RTL), Home, End, Page keys, Space ticks, Enter and double-click activate, Delete sends Remove when offered, Ctrl+arrows and drag reorder when reorderable (on_move). Pictures contained and smooth on surface.deep, never tinted; caption and detail under; tick and badge at the top start corner; Rotate and Remove as small icon buttons (the WP-UIK-22 glyphs) at the top end on hover and focus. ListBox and ListBoxOption nodes with name, description, position, set size, selected and toggled; the actions as part nodes named "Rotate {name}" and "Remove {name}" from tile_grid.* keys.
Gallery: fill apps/gallery/src/view/canvas/tile_grid.rs only, tiles cut from the image viewer section's computed picture.
Tests and budget: as the entry says.
Docs: SPEC.md bullet, docs/lists.md (the tile grid), docs/accessibility.md, UIK rows, progress.
Report as the rules say.
```

### WP-UIK-29 — Held input across focus loss, and frame stamps

- **Finish line.** Core delivers a release for every held key and a `PointerUp` to the pressed widget when the window loses the focus; `App::frame_stamp`, `Host::frame_stamp`, `FrameRecord::{stamp, t_us}`, `log::now_us`, `log::frames_since`, the `stamp_at_least` condition for `wait_for`, and `HarnessBuilder::render_frames`, as in [platen-gaps.md](platen-gaps.md) section 12 (UIK-292, UIK-294).
- **Budget.** `make budget` unchanged within noise; recording a frame with its stamp under 5 µs.
- **Tests.** Core unit tests for the releases; `crates/lintel-test/tests/held_input.rs` (`on_hold` by Space and by pointer, and a `bind_hold` shortcut, each ended by window focus loss); `crates/lintel-test/tests/frame_stamps.rs` (on the test adapter and the headless runner); no golden changes.
- **Evidence.** `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-29/`: a README with a sample `wait_for` `stamp_at_least` exchange, and a latency table from the frame-stamps test (stamp to frame, with and without `render_frames`).
- **Stack.** Layer 12, branch `feat/held-input-stamps`, parent `feat/tile-grid` (runs beside WP-UIK-28; starts from `main`).

```text
Package: WP-UIK-29 — Held input across focus loss, and frame stamps. Worktree ~/source/worktrees/lintel/held-input-stamps, branch feat/held-input-stamps from main after WP-UIK-22 and WP-UIK-26 are merged. Stack layer 12; stack parent: feat/tile-grid (you run beside it; start from main, the orchestrator rebases).
Goal: docs/platen-gaps.md section 12.
1. Releases on focus loss (crates/lintel-core/src/runtime.rs): keep the set of keys pressed and not yet released; on Event::WindowFocused(false), before the existing handling, deliver WidgetEvent::Key with pressed false for each (bubbling from the focused widget, as key() does) and WidgetEvent::PointerUp (last pointer position, held button) to the widget holding the press instead of clearing ui.pressed silently; no Click. Leave the shell's dropping of synthetic key events alone (UIK-137).
2. Frame stamps: App::frame_stamp(&self) -> u64 with a 0 default (crates/lintel-core/src/app.rs); Host::frame_stamp() with a 0 default in crates/lintel-shell/src/child.rs, implemented for Runtime as app().frame_stamp(), read right after Host::frame(). FrameRecord gains stamp and t_us (microseconds on the log ring's clock when the frame was presented); add log::now_us() and log::frames_since(frame). Fill them at the existing record_frame sites in app.rs (after present) and headless.rs. Add Condition::StampAtLeast { stamp_at_least } to protocol.rs, handled in dispatch.rs and batch.rs, replying with the first matching FrameRecord. In crates/lintel-test/src/drive.rs record a frame with the stamp on each idle paint; HarnessBuilder::render_frames(bool) (off by default) renders each idle paint with CpuBackend::fast() first.
Do not touch any widget module, the gallery, lintel-scene, lintel-render or the Platform trait.
Tests and budget: as the entry says. No golden may change.
Docs: SPEC.md bullet (and "Interfaces" for App::frame_stamp), docs/drive.md (the condition and the frame record's new fields), UIK rows, progress.
Report as the rules say.
```

### WP-UIK-30 — The Afterglow ladder, Afterglow Charcoal and app-level overrides

- **Branch.** `feat/themes`, stack parent `feat/slider`.
- **Finish line.** `afterglow-charcoal` and `ThemeId::LADDER`; `ThemeId::for_system` gives `afterglow-dark` on a dark desktop; `ThemeOverride` with a contrast gate, `Theme::load_with`, `Command::set_theme_override` and `ShellOptions::theme_override`; gallery goldens in every theme; a swatch sheet of Afterglow, Dark, Light and both Charcoal grounds.
- **Owns.** `themes/afterglow-charcoal.json`, `crates/lintel-tokens/**`, the theme parts of `lintel-core`'s `runtime.rs`, `task.rs` and `app.rs` and of `lintel-shell`'s `app.rs` and `headless.rs`, the gallery's theme labels and `tests/pages.rs`, `docs/theming.md`.
- **Evidence.** `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-30/`.

### WP-UIK-37 — What an installer's window needs

- **Owns.** Core focus and keys, buttons and choices, fixed-size and centred windows, automation ids, high contrast on Windows, font features, headless pictures, `third_party/accesskit_windows` (UIK-446 to UIK-456).
- **Evidence.** `~/Documents/Liminal HQ/Liminal Installer/runtime-options/WP-RTO-11/b/`.

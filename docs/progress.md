# Progress

A phase log, newest first. Each entry says what is done and what is next, so a fresh agent can resume from this file and `docs/work-packages.md`.

## 2026-12-22 — WP-UIK-37: what an installer's window needs

### Done

- Focus and keys: `Element::initial_focus` and `tab_last`, `Button::default_button`, mnemonics on buttons and choices (UIK-446 to UIK-449).
- Windows of a fixed size and centred windows (UIK-450, UIK-451); automation ids (UIK-452); high contrast read on Windows.
- Optional mono and heading faces, `SharedText` in `lintel-text` and PNG pictures in `lintel-render` (UIK-453, UIK-454).
- `accesskit_windows` patched for `AccessKey` and `HeadingLevel`; an `atspi` feature for the AT-SPI bridge on Linux (UIK-455, UIK-456).
- Tests in `crates/lintel-test/tests/runner_asks.rs`; one new golden (`widgets/mnemonics-alt`), no existing golden changed. Checked in a real window under a headless mutter (X11) and on Windows 11.

### Next

- The installer pins the merged commit and patches `winit` and `accesskit_windows` from it.

### Not verified

- Narrator and Orca; a real Wayland window; two monitors; Windows 10; a mnemonic outside ASCII or in a right-to-left label.

## 2026-12-18 — WP-UIK-36: the second round of gaps from Platen

### Done

- Tasks: `Task::blocking_maybe`, `Task::every`, `Task::cancel`, `Task::reprioritise` and `TaskHandle::set_priority`; `Task::untracked` says what it leaves uncounted (UIK-436 to UIK-438, UIK-441).
- Harness: `queue`, `deliver_queued`, `dispatch_burst`, `with_app`, `drain_announcements` and `newest_announcement` (UIK-439, UIK-440).
- Widgets: `MenuItem::shortcut_key`, `shown_shortcuts`, `toast_above`, `ImageView::chip_tooltip`, and the quick-action fit as public constants with `TitleBar::quick_actions_needed` (UIK-442 to UIK-445).
- Size (`cargo xtask size --report`): GPU and CPU 18,400,264 (UIK-434) to 18,410,264 bytes (+10,000), CPU only 12,361,240 to 12,371,176 (+9,936); budgets unchanged.
- Tests in `crates/lintel-test/tests/gaps_two.rs`, `image_view.rs` and unit tests in `menu_model.rs` and `title_bar.rs`; two new goldens (`widgets/toast-above`, `widgets/image_view-chip-tooltip`), no existing golden changed.

### Next

- Platen adopts the new calls in its next package.

### Not verified

- The chip tooltip and `toast_above` in a real window (no display here); the quick-action fit is still an estimate. The harness tree reads already showed the newest announcement on this base, so the reported "oldest shown" was not reproduced.

## 2026-12-18 — WP-UIK-35: flaky idle accounting fix

### Done

- The flaky `a_job_blocked_in_recv_blocking_is_idle_and_an_item_for_it_is_work` was a real race in the executor: the work total read the guards and then the sources, and a job waking from `recv_blocking` moves its count from one to the other, so a read could see it in neither. `Tracker::moving` and a retrying `Tracker::busy_total` close it (UIK-435), with a deterministic unit test in `exec/tracker.rs`.
- The test failed 5 in 400 runs before and 0 in 1,500 after.

### Next

- Nothing open for this package.

### Not verified

- Other interleavings in the executor beyond the guard and source move are covered by reading the code, not by a model checker.

## 2026-12-18 — WP-UIK-34: timers and virtual time

### Done

- `exec::sleep`, `exec::interval` and `Task::after` on the runtime's clock, `Runtime::advance_clock` and `Runtime::next_deadline`, with the deadline map in `crates/lintel-core/src/exec/timer.rs` (UIK-429, UIK-430).
- The winit shell sleeps with `ControlFlow::WaitUntil` the earliest deadline and pumps on `ResumeTimeReached`; the headless runner waits with a timeout to the deadline; `Host::set_clock` and `Host::next_deadline` (UIK-431).
- The harness's `advance` is virtual time: it fires the timers and runs to idle; `Harness::next_deadline` (UIK-432). The drive interface's idle wait does not block on running jobs.
- `progress::ticker` rebuilt on `interval` with no thread and no sleep, same signature (UIK-433).
- Size: GPU and CPU 18,368,264 to 18,400,264 bytes (+32,000), CPU only 12,329,304 to 12,361,240 (+31,936) (UIK-434).
- Tests: `crates/lintel-test/tests/timers.rs` (16: sleep, `Task::after`, debounce with `.keyed`, `.unique`, abort, idle accounting, interval with skipped ticks, the ticker) and the headless runner's 50 ms timer test. The existing tests and goldens pass unchanged.

### Next

- Platen adopts the timers in WP-PLT-35 (the 150 ms settle as `Task::after(..).keyed(..)`, the "Still connecting" tick).

### Not verified

- The winit loop with a real window (no display here): `ControlFlow::WaitUntil` and `ResumeTimeReached` are the same `Runtime` calls the headless runner's test covers. The 16 ms (Linux) and 32 ms (Windows) timer accuracy is not measured, and the Windows job has not run.

## 2026-12-18 — WP-UIK-33: async tasks

### Done

- The executor (`crates/lintel-core/src/exec/`), `Task::{future, stream, blocking, blocking_stream, with_proxy}`, the shaping methods, `TaskHandle`, `AbortOnDrop`, `TaskGroup`, `CancelToken`, `Pool`, `Emitter`, `channel`, `bounded`, `Busy`, the free `blocking` and `blocking_on`, `App::started` and `App::task_failed`, exact idle accounting behind `is_settled` and the drive interface's `settled`, and queued announcements (UIK-412 to UIK-428). `Task::spawn` and `Proxy` are unchanged in meaning.
- The harness: `run_until_idle`, `step`, `inline_blocking`, `idle_timeout`; the drive `idle` waits for activity.
- Size, measured with `cargo xtask size --report`: GPU and CPU 18,287,176 to 18,368,264 bytes (+81,088), CPU only 12,234,200 to 12,329,304 (+95,104), against growth of 100 KB each.
- Tests: `lintel-core/tests/exec.rs` (39), `exec_budget.rs` (2, in `make budget`), `lintel-test/tests/tasks.rs` (9), `apps/gallery/tests/tasks.rs` (5, new goldens `gallery/tasks*`), the headless runner's test; the announcement test that expected the last of two to win now expects one per update. The 1324 existing tests and their goldens pass unchanged.
- The gallery's Background tasks page, reached by name and not listed in the sidebar (UIK-426).

### Next

- WP-UIK-34: timers and virtual time, done above (`sleep`, `interval`, `Task::after`, `Runtime::next_deadline`, the shell's `WaitUntil`, the harness's `advance`, the progress ticker without a thread).
- Platen's packages (WP-PLT-34 on) adopt `started`, `Task::blocking` and `Task::stream`.

### Not verified

- The winit shell with a real window (no display here): its path to `started` and the wake is the same `Runtime` code the headless runner test covers. The Windows job. The release latency budgets ran on Linux only.
- Existing goldens are unchanged, but a sidebar row for the tasks page would redraw them all (an owner decision).

## 2026-12-18 — WP-UIK-32: names, quick actions and the review's gaps

### Done

- The names rule: `App::title` (the app's name and fallback), `App::instance_title` and the provided `App::window_title`; `TitleBar::instance_title` (UIK-400, UIK-401). The gallery and the About window follow it (UIK-411).
- Quick actions: `quick_actions::{QuickAction, QuickActions}`, `TitleBar::quick_actions` and `available_width`, `EventCx::roving_origin` in core (UIK-402 to UIK-405).
- The gaps: the chip's style, placement and muted outline (UIK-406), `toast_layer_inset` and `Label::align` (UIK-407), the first appearance (UIK-408), tile captions at large text, cursors and the flat menu's keys (UIK-409), the left-to-right isolate (UIK-410).
- Tests: `crates/lintel-test/tests/quick_actions.rs` (goldens `chrome/quick-actions*`), `gaps_uik32.rs`, the chip tests in `image_view.rs` and the large-text test in `tile_grid.rs`; the gallery goldens are re-recorded.

### Next

- Platen moves to `instance_title` and drops its appearance workaround (PLT-360), its toast and chip workarounds and its own keys for the flat menu; the chip's tooltip (G-PLT-31a) is still to build.

### Not verified

- No real desktop, screen reader or Windows run. The strip's collapse is an estimate from the window width, not a measurement of the bar's content.

## 2026-12-18 — WP-UIK-31: fixes from the Platen design review

### Done

- `Segmented` builder with `fill(bool)`; the plain `segmented` and `segmented_icons` now hug their options at the start of their column (UIK-390).
- A disabled `Button` draws its label at 40% of the primary text colour and a bordered one's outline in `border-subtle` (UIK-391).
- `Dropdown`'s closed label is one line with an ellipsis, in a field of any width, with the full text as its accessible value (UIK-392). `control::ellipsise` is shared with the title bar.
- `RotateLeft` and `RotateRight` redrawn as open circular arrows (UIK-393), with a sheet golden at 16, 20 and 24 px on light and dark.
- A narrow-column demo at the end of the Canvas toolbar section (UIK-394), `crates/lintel-test/tests/review_fixes.rs` and its goldens, and the re-recorded goldens listed in the pull request.

### Next

- Platen adopts `Segmented::new(..).fill(true)` in the column, the plain switch in Preferences, the one-line dropdown, and drops the glyph catalogue strings for the rotate icons.

### Not verified

- No real desktop, screen reader or Windows run. The dropdown has no tooltip for a cut label; assistive technology reads the full value.

## 2026-12-18 — WP-UIK-28: the tile grid and strip

### Done

- `lintel_widgets::tile_grid`: `Tile`, `TileAction`, `TileLayout` and `TileGrid` (UIK-380 to UIK-387). Tiles with a contained picture, caption, detail, tick and badge; a wrapping grid and a strip; single and multi selection; keys in two dimensions in both reading directions; Rotate and Remove buttons; reorder by Ctrl and the arrows and by drag, with the drop committed by the click after the release so an interruption cancels it; scrolling that follows the highlight; a list box tree with a button per action.
- The Canvas page's tile section (a grid of five items and a strip of ten pages), `crates/lintel-test/tests/tile_grid.rs` with goldens `widgets/tile_grid-*` (none, one, five, strip, hover, drag, ar-XB, en-XA), the re-recorded `gallery/canvas*` goldens, and `make tile-grid-budget` in `make validate`.

### Next

- Platen swaps `widgets/tile.rs` and `preview/items.rs` for `TileGrid` with `TileLayout::Wrap` (Items view) and `TileLayout::Strip` (page strip); see `lintel-gaps.md`.
- A wrapped grid inside an outer scroll view does not follow the highlight (UIK-380); an app that wants it gives the grid a bounded height instead.

### Not verified

- No real desktop, touchpad, screen reader or Windows run: pointer drags, the cursor shapes and the tree were exercised through the harness only.

## 2026-12-18 — WP-UIK-29: held input across focus loss, and frame stamps

### Done

- Core remembers held keys and the pressed pointer, and the window losing the focus, or the new `Event::InputInterrupted`, releases them: a key release to the focused widget's chain and a `PointerUp` (last position, held button, no click) to the widget holding the press (UIK-370, UIK-371). The shell sends the interruption to a window a modal dialog blocks (UIK-371).
- `App::frame_stamp`, `Host::frame_stamp`, `FrameRecord::{stamp, t_us}`, `log::{now_us, frames_since, first_stamped}` and the `stamp_at_least` condition, with the windowed shell, headless runner and test adapter recording frames with their stamps; `HarnessBuilder::render_frames` (UIK-373 to UIK-376).
- `crates/lintel-core/tests/held_input.rs`, `crates/lintel-test/tests/{held_input,frame_stamps}.rs` and a shell test for the headless path. No golden changed.

### Next

- Platen needs no code for the releases; its latency gate reads `log::now_us`, `App::frame_stamp` and `wait_for` `stamp_at_least`.
- The shell's headless test runs only with `--features drive`, which `make validate` does not build; a CI job for the drive-featured shell tests would close that.

### Not verified

- No real window: Alt+Tab on X11 or Wayland, a modal dialog opening over a held key, and the windowed shell's `t_us` were not run on a desktop; the harness and the in-process headless target stand in for them.

## 2026-12-18 — WP-UIK-26: two-axis scrolling

### Done

- `ScrollAxis`, `scroll_view_axis`, core's second offset and widths, `EventCx::scroll_by_x`, keep-in-view on both axes and the node's `scroll_x` and `scroll_y` (UIK-360 to UIK-367). `scroll_view` is the vertical case and every existing golden is byte-identical.
- The Layout page's scroll section (a strip and a board, UIK-368), `crates/lintel-core/tests/scroll_axis.rs`, `crates/lintel-test/tests/scroll_axis.rs` with goldens `widgets/scroll-horizontal-*` and `widgets/scroll-both-*` (LTR and ar-XB); `make scroll-axis-budget` in `make validate`.

### Next

- Platen's Items strip (WP-UIK-28) sits in a `Horizontal` view and keeps the highlighted tile in view; its settings column on a short window uses a vertical view.
- Assistive technology has no action to scroll a view (core has none to route), and a focus ring at the very edge of a view is clipped by it, as in the vertical view.

### Not verified

- No real desktop, touchpad, screen reader or Windows run; the wheel, Shift, keys and thumb drags were driven by the harness, and the shell's sign of a sideways wheel delta was read from `app.rs`, not observed.

## 2026-12-18 — WP-UIK-30: the Afterglow ladder, Charcoal and app-level overrides

### Done

- `afterglow-charcoal` (UIK-350, UIK-351), `ThemeId::LADDER`, the system mapping to `afterglow-dark` and `ShellOptions::follow_system_theme` (UIK-352, UIK-353).
- `ThemeOverride`, `Theme::load_with`, the contrast gate, `Command::set_theme_override` and `ShellOptions::theme_override` (UIK-354 to UIK-356).
- Gallery goldens in every theme for Chrome, Forms, Lists, Progress and Canvas, and Forms and Canvas with Charcoal's `#2b2b2b` ground.

### Next

- Platen (a second, small package): the theme list from `ThemeId::LADDER`, `theme.rs` on `ThemeId::for_system`, the `follow_system_theme` and `theme_override` fields in its `ShellOptions`, `theme-override.toml` and the Preferences line.
- The owner picks Charcoal's ground from the swatch sheet (default `#1f1f1f`).

### Not verified

- No real desktop: a dark or light desktop was simulated with appearance events. The shell's use of `follow_system_theme` and `theme_override` was compiled, not run in a window.

## 2026-12-18 — WP-UIK-25: the slider

### Done

- `lintel_widgets::slider::Slider` and `slider_with_field` (UIK-340 to UIK-346): step grid, big step, ticks with labels, detent, `reset_to`, marker, inline label with a label-above fallback, `invalid`, `on_change` at most once a frame while dragging and `on_commit` on release, keys, wheel while focused, double click, Escape in a drag, `Grab` and `Grabbing`, the `Slider` node with `SetValue`, and the pair with a number field and a trailing element.
- The Inputs page's slider section (UIK-347) and `crates/lintel-test/tests/slider.rs` with goldens `widgets/slider-*`; `make slider-budget` in `make validate`.

### Next

- Platen's adjustments use `slider_with_field(.., Some(reset_button))` with `label_inline(96.0)`.
- A trailing `on_change` for a pointer that rests mid-drag needs a core hook that calls a widget on the next frame (UIK-341). A pair whose field has a hint, or a slider with tick labels in a pair, does not line up (UIK-344).

### Not verified

- No real desktop, pointer, screen reader or Windows run; drags, keys, cursors and the frame clock were driven by the harness. The frame limit relies on the shell advancing the runtime clock once a frame, read from `app.rs`, not observed.

## 2026-12-12 — WP-UIK-22: icon buttons, canvas glyphs and the toolbar

### Done

- Fifteen glyphs in the ribbon set with SVG masters (UIK-331); `Button::icon`, `icon_only`, `toggled` and `on_hold` (UIK-332 to UIK-334); `Shortcuts::bind_hold` (UIK-335); `segmented_icons` and `toolbar` (UIK-336, UIK-337); `button::paint_glyph` (UIK-338).
- Core: `Widget::roving_focus` and `EventCx::stops` give the toolbar one Tab stop (UIK-330).
- The Canvas page's toolbar section (UIK-339) and `crates/lintel-test/tests/icon_buttons.rs` with goldens `widgets/{button-icon,segmented-icons,toolbar,glyphs}-*`.

### Next

- Platen swaps its hand-drawn strip for `toolbar`, `Button::icon_only` and `bind_hold` for `\`. WP-UIK-29's focus-loss releases end a hold without any change here.
- A segmented switch inside a toolbar keeps Home and End only while they change its choice; a toolbar of nothing but text fields would need arrows of its own.

### Not verified

- No real desktop, screen reader or Windows run; the cursor, tooltips and holds were driven by the harness. The glyphs were judged by eye at 16, 20 and 24 px on the CPU renderer only.

## 2026-12-12 — WP-UIK-24: the collapsible section and the split pane

### Done

- `lintel_widgets::section::section` with `trailing`, `leading`, `summary` and `description` (UIK-321 to UIK-324): a 32 px heading row with a mirrored chevron, wrapping title and summary, Enter, Space and click toggling, a trailing element that is its own Tab stop, and the `expanded` heading with a body group.
- `lintel_widgets::split::split` with `limits`, `default_position`, `collapsed`, `on_collapse` and `step` (UIK-325 to UIK-328): a 6 px divider with the column-resize cursor, drag, double click, keys in both reading directions, collapse, and the `Splitter` node.
- The Layout page's sections and split panes section (UIK-329) and `make section-split-budget` in `make validate`.
- `crates/lintel-test/tests/section_split.rs` (27 tests, goldens `widgets/section-*` and `widgets/split-*`, the Layout page's goldens; the test window for Layout is 900 px tall).

### Next

- WP-UIK-26 fills the scrolling half of the Layout page. Platen swaps its fixed 340 px column for `split(..).limits(300.0, 460.0, 360.0)` and its `Section` for `section`.
- Core could let a heading name its body (`controls`), add `expanded` to the accessibility dump, and a semibold face could be bundled for the title (UIK-322 to UIK-324).

### Not verified

- No real screen reader or Windows run; the dumps are the harness's. The divider and the heading were driven by the harness, not a mouse, and the cursor shape was read from the runtime, not seen on a desktop.

## 2026-12-12 — WP-UIK-23: text field hints and errors, and the number field

### Done

- `TextField::{hint, error, suffix, on_commit, draft, spin}` and `SpinValue` (UIK-310 to UIK-313): notes under the box, a unit inside it, a draft kept in the widget, commit on Enter and blur, and the `SpinButton` node. A field without them paints and measures as before: every existing text field golden is byte-identical.
- `lintel_widgets::number_field::NumberField` (UIK-314 to UIK-317): keys, Shift and Page big steps, Home and End to the range, the focused-only wheel, two 16 px steppers named from `number_field.*`, parse, clamp, snap, round, commit, `SetValue` from assistive technology.
- The Inputs page's number field section (UIK-319); `make number-field-budget` in `make validate` (UIK-318).
- `crates/lintel-test/tests/number_field.rs` (32 tests: keys and steps, parse cases, commit on blur, drafts, steppers, the spin node, right to left, goldens `widgets/number_field-*`, `text_field-hint-*`, `text_field-error-*`, the budget) and 6 unit tests in `number_field.rs`. The gallery's Inputs goldens were re-recorded.

### Next

- WP-UIK-25 builds the slider with a field beside it on this widget. A core `Increment` and `Decrement` action would let assistive technology press the steppers (UIK-315).

### Not verified

- No real screen reader or Windows run; the dump is the harness's. The wheel and a stepper press were driven by the harness, not a mouse.

## 2026-12-12 — WP-UIK-21: live images

### Done

- `lintel_scene::image::LiveImage` (UIK-268, UIK-291, UIK-305, UIK-308): id, generation, 32-generation history of row bands, `write_rows`, `write_rect`, `resize`, `image()` with a `LiveTag`, copy on write with a spare buffer, and `Image::downscaled_rows`; 15 scene unit tests (13 in `live.rs`, 2 for `downscaled_rows`).
- CPU and GPU backends (UIK-306, UIK-307): one cache entry per live image updated in place (the CPU backend prepares only the changed output rows, byte for byte a full prepare; the GPU backend uploads whole), and entries not drawn for 120 renders dropped before the 256-entry clear, which was the viewer's 18 ms worst frame.
- `crates/lintel-test/tests/live_image.rs` (12 tests: band equality, touched rows, history overflow, one entry after 300 replacements and a resize, stale entries, the allocation gate, `Picture` and `ImageView` overlay use, GPU parity) and `make live-image-budget` in `make validate`. No golden changed.

### Next

- WP-UIK-22 and later fill their own sections. Platen moves its preview and per-selection overlays onto `LiveImage`.

### Not verified

- The GPU path ran only where `LINTEL_GPU_PARITY=1` and an adapter (software included) was present, and no GPU timing was taken. A partial GPU upload was not tried (UIK-309). No app has driven a `LiveImage` yet.

## 2026-12-12 — WP-UIK-20: the image viewer and marquee layer

### Done

- `lintel_widgets::image_view::ImageView` (UIK-296 to UIK-304): the contract of `docs/platen-gaps.md` section 3 in `image_view.rs` and four modules beside it (`transform`, `paint`, `input`, `keys`, `access`): zoom and pan maths, painting (surround, glass, picture with ready rows and scan line, overlays as independent layers, the dim, marquees with handles and chips, scroll indicators), the pointer (draw, move, resize, rotate, select, tick, double-click, context, middle and Space pan, wheel, thumbs), cursors, the keyboard table, and the accessibility tree.
- The Canvas page's image viewer section (a test target drawn in code, three marquees, dim switch, zoom buttons, readouts); `make image-view-budget` in `make validate`.
- Tests: 13 unit tests of the transform, 45 viewer tests in `crates/lintel-test/tests/image_view.rs` (painting, pointer, keyboard, accessibility, a driver dragging a handle), 3 budget scenarios (`image_view_budget.rs`), one gallery page test. Goldens `widgets/image_view-*` (new) and `gallery/canvas*` (re-recorded, the only existing goldens changed).

### Next

- WP-UIK-21 (live images) removes the image cache's 256-entry clear that shows in the live case's slowest frame; WP-UIK-22 and later fill their own sections.

### Not verified

- No real pointer, wheel or touchpad: the feel of the 3 px drag threshold, the 12 px handle hit radius, the wheel's zoom rate and Space panning is untested. No screen reader read the tree, and the options' `Click` and `Focus` actions are not routed (UIK-302). The GPU backend drew nothing of this. A turned overlay draws upright (UIK-297).

## 2026-12-12 — WP-UIK-19: the marquee model and the scaffold

### Done

- Scaffold (UIK-270, UIK-286): `image_view`, `marquee`, `number_field`, `section`, `slider`, `split`, `tile_grid` and `toolbar` registered in `lintel-widgets` as stubs; the gallery's Canvas, Inputs and Layout pages with one empty section file, `State`, `Event` and `Msg` variant each; the catalogue markers and page strings; the three pages' goldens (1x, 2x, en-XA, ar-XB, accessibility tree). Every existing gallery golden that shows the sidebar gained its three rows and nothing else (67 images, 12 trees).
- `lintel_widgets::marquee` (UIK-265, UIK-282 to UIK-285, UIK-287): the contract of `docs/platen-gaps.md` section 2, with 31 unit and property tests (2,000 cases each, fixed seed, no new dependency) and `hit` at 0.45 µs over 50 marquees.

### Next

- WP-UIK-20 builds the viewer on this module. Wave 3 packages fill their own section files.

### Not verified

- No window was opened on a real display; the pages are checked through the headless harness and its goldens. The marquee's feel under a real pointer (handle sizes, the rotate handle's distance) is untested until the viewer exists.

## 2026-12-12 — Core input and label wrapping (WP-UIK-18)

### Done

- `lintel-core`: `EventCx::click_count` (500 ms and 6 px on the runtime's clock) and `EventCx::pointer`; `Widget::cursor` with `CursorShape` and `CursorCx` (new `cursor.rs`), resolved by `Runtime::cursor`; `Bounds::min_content`, set by layout when it asks a leaf for its least width; `Label::wrap`. Decisions UIK-263, UIK-264 (built) and UIK-274.
- `lintel-shell`: `Host::cursor`, applied by `app.rs` through winit's `CursorIcon` only when it changes (resize edges still win), and recorded by the headless runner. No `Platform` change.
- `lintel-test`: `Harness::{cursor, double_click, drag, press_button}`.
- Tests: `crates/lintel-core/tests/input.rs` (15), `crates/lintel-test/tests/core_input.rs` (11), `widgets/label-wrap-*` goldens (en-CA, en-XA, ar-XB at 1x and 2x). No existing golden changed.

### Next

- WP-UIK-20 (the image viewer) builds on these; WP-UIK-24 and WP-UIK-25 use the cursors and the click count. The gallery's `TEXT_WIDTH` work-around stays until a later change adopts `Label::wrap`.

### Not verified

- Cursors on a real desktop (Wayland's cursor-shape protocol, X11, Windows): only the mapping to `CursorIcon` is unit tested and the harness reads core's answer. The desktop's own double-click time is not read.

## 2026-12-12 — Platen's live-adjustment gaps (G18 to G22) folded into the plan

### Done

- `docs/platen-gaps.md`: G18 to G22 decided. G18 (image layers) widens the viewer's `RegionOverlay` with `opacity`, drawing order and per-overlay caching (UIK-290). G19 (fast-changing images) widens `LiveImage` with a spare buffer, `resize` and one cache entry per live image, and drops stale plain-image entries (UIK-291). G20 (key release) is mostly there already: core delivers releases; `on_hold` ignores repeats and `Shortcuts::bind_hold` joins WP-UIK-22 (UIK-292). G21 (slider extras) adds `marker`, `label_inline` and a trailing slot to WP-UIK-25 (UIK-293). G22 (input-to-frame timing) is `App::frame_stamp` in the drive log's frame records with a `stamp_at_least` wait (UIK-294).
- New package WP-UIK-29 (releases when the window loses the focus, and frame stamps), wave 6 beside WP-UIK-28, layer 12 of the stack (UIK-295). Briefs of WP-UIK-20, 21, 22 and 25 updated; WP-UIK-25 now also waits for WP-UIK-22.
- Decision ids UIK-274 to UIK-289 are left free for the builders of the running wave.

### Next

- Unchanged for waves 1 to 5. Wave 6 now runs WP-UIK-28 beside WP-UIK-29.

### Not verified

- Nothing was built or run; the additions were checked against the code at `30fda15` by reading (key delivery, the image caches, the drive frame log). See the plan's "Not verified".

## 2026-12-12 — Platen's gaps planned

### Done

- `docs/platen-gaps.md`: the toolkit pieces the Platen scanning app needs, decided gap by gap (UIK-261), with each package's contract, tests, gallery section and budgets, and how Platen swaps its app-local fallbacks for them.
- `docs/work-packages.md`: WP-UIK-18 to WP-UIK-28 in six waves of at most two builders (UIK-271), with file ownership and ready-to-paste briefs; each package is a layer of a stack of pull requests on `liminal-hq-labs/lintel` (UIK-262).
- Decisions UIK-261 to UIK-272; `SPEC.md` lists the packages under "Platen's additions" as not built yet.

### Next

- Wave 1: WP-UIK-18 (core input and label wrapping) beside WP-UIK-19 (marquee model and the widget scaffold). Then WP-UIK-20 (image viewer) beside WP-UIK-21 (live images).

### Not verified

- Nothing was built or run; the contracts were written from reading the code at `a845d99`. See the plan's "Not verified".

## 2026-12-09 — Narrow windows and named buttons

### Done

- `Button::accessible_name` (UIK-259) and radio options that wrap in a narrow column (UIK-260). Test: `crates/lintel-test/tests/narrow.rs`.

## 2026-12-08 — Error tone for labels

### Done

- `LabelTone::Error` (UIK-258). Test: `reference.rs` unit test over every theme.

## 2026-12-08 — Dialog buttons stay in view

### Done

- A dialog's body and outer column may shrink (UIK-257), so a scrolling form leaves the buttons on screen. Test: `crates/lintel-test/tests/dialogs.rs`.

## 2026-12-08 — Theme at run time and light-theme contrast

### Done

- `Command::SetTheme(ThemeRequest)` (UIK-255): an app applies Light, Dark or Follow the system without a restart. Test: `crates/lintel-core/tests/appearance.rs`.
- Light-theme legibility (UIK-256): `Theme::nav_text()` for unselected sidebar items, a neutral disabled button, and contrast tests over the sidebar's states and every button variant and state in all four themes. The sidebar, button and gallery goldens that show them are re-recorded.

### Not verified

- A real desktop's light or dark change while the app runs (the scheme is injected in the test); Windows and macOS.

## 2026-12-08 — Blur message and held close

### Done

- `TextField::on_blur` (UIK-253) and `App::close_requested` with `Host::close_allowed` (UIK-254), for Remix Builder's autosave and its "Save changes?" question. Tests: `crates/lintel-test/tests/blur_and_close.rs`.

### Not verified

- A real window's close button on Wayland and X11 beyond the Remix Builder run under Xvfb; Windows and macOS.

## 2026-12-08 — Menu icons

### Done

- Menu items and submenus take an icon (UIK-252): an aligned icon column per panel, the ribbon's glyphs tinted with the label, mirrored where they point (Undo, Redo, Play), nine new glyphs (Build, Check, Preferences, Keyboard, About, Stop, Play, Recent, Commands).
- Goldens: `menus/file-open-icons`, `edit-open-icons`, `view-open-icons`, `app-open-icons`, `edit-icons-light|dark|classic`, `edit-open-icons-ar` (1x and 2x). Every earlier menu golden is unchanged.

### Not verified

- A real window and the popup-surface path (the goldens draw inside the window); Windows and macOS; a screen reader (the names are unchanged, by test).

## 2026-12-08 — The MCP server and app-registered actions (WP-UIK-D6, D9)

### Done

- `lintel-mcp` (`docs/drive-mcp.md`): the stdio MCP server with seventeen tools, `start` (headless or on a private Xvfb display, display variables removed, private runtime folder, own process group), `attach` through the session file, `stop`, output rings, allowed roots and a recorder.
- App-registered actions (UIK-251): `DriveActions`, `Schema`, the `actions` and `call` methods and batch step, `ShellOptions::drive`, `Harness::with_actions`; the gallery registers `gallery.page` and `gallery.show`.
- `lintel-mcp` in release is 754,032 bytes (the plan's ceiling is 2.5 MiB); `cargo xtask size --drive` passes: the default and CPU-only gallery hold no drive strings.
- Tests: `crates/lintel-mcp/tests/protocol.rs` (handshake, tool names, roots, environment), `crates/lintel-mcp/tests/gallery.rs` (the gallery driven through `tools/call`: headless, on a private Xvfb display, attached, and ended when the server's input closes), actions and schema in `crates/lintel-test/tests/drive.rs` and `schema.rs`.
- **The winit `ShellEvent::Drive` path now ran against a real window** (a private Xvfb display, no window manager): the same tool calls pass there as headless, and the shell drew frames.

### Not verified

- Windows and macOS (the launcher's group kill uses `kill` on Unix); a window manager's decorations, shadow and popups on Xvfb (there was none); the GPU renderer under Xvfb (the run used what `LINTEL_RENDERER=auto` chose).
- The CI jobs (WP-UIK-D7): written nowhere, since Lintel has no remote.

### Next

- WP-UIK-D7 (workflows, a `make drive` target), recorded drive scripts with `expect_png` and `expect_a11y`, the hand-kept `schema/drive-1.json`.

## 2026-12-08 — The drive interface (WP-UIK-D1 to D5, D8)

### Done

- `lintel-drive`: the `lintel-drive/1` protocol, tree snapshot with paths and visibility, selectors, the query language with fourteen checks, typed batches, screenshots drawn from the display list, log and frame rings, the dispatcher and the local server (UIK-243 to UIK-246; how it works is `docs/drive.md`).
- Seams in core and the `Host` trait (UIK-249); `DriveTarget` for `Harness` and `Harness::drive`; the shell's `drive` feature, `ShellEvent::Drive`, frame timings and the "— driven" title; the headless runner, `LINTEL_HEADLESS=1` (UIK-247).
- A card's surface is an unnamed accessibility group (UIK-248), so a query checks equal card heights in the existing grid: `crates/lintel-test/tests/cards.rs`.
- Tests: 54 in `lintel-drive` (protocol round trips, each check passing and failing with its offenders, selectors, bounds at 1x, 1.5x and 2x, paths, reading order in RTL, screenshots, server auth, `busy`, limits and file modes), `crates/lintel-test/tests/drive.rs` (each method against a small app; a screenshot equals the harness frame pixel for pixel at both scales), `crates/lintel-core/tests/settled.rs`, and the live smoke test `apps/gallery/tests/drive_headless.rs` (the gallery headless, no display variables, driven over its socket). `cargo nextest run --workspace --locked` under `xvfb-run`: 869 passed, 2 skipped.
- `cargo xtask size --drive`: the default and CPU-only release gallery binaries hold no drive strings and are within budget (17,698,832 and 11,647,416 bytes); the control build with the feature holds them and weighs 1,046,248 bytes (about 1.0 MiB) more than the default, over the plan's 450 KiB estimate (reported, not gated).
- Evidence: `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-D-drive/` (all eight gallery pages, one batch over the socket).

### Not verified

- The winit `ShellEvent::Drive` path against a live window (under `xvfb-run` with mutter, or a real desktop): it compiles and clippy passes with the feature on, but nothing ran it. Only the headless loop answered requests.
- Windows (loopback TCP; the server's tests run it on Linux only) and macOS (the shell half is a placeholder).
- Popups in the winit shell, `wait_for` with background work (`is_settled` cannot see a running task), the UI thread blocking during a long `wait_for`, the peer's uid on a Unix socket (not checked).
- `make validate` in full: the banner check, GPU parity and the Docker goldens were not run; fmt, clippy (with and without the feature), nextest, headers, `check-i18n`, `check-tokens`, `cargo deny`, markdownlint and `xtask size --drive` were.

### Next

- WP-UIK-D6, the MCP server (`lintel-mcp`), then D9 (app-registered actions) and D7 (CI jobs, the `make drive` target); recorded drive scripts for D3 (`run_script`, `expect_png`, `expect_a11y`) and the hand-kept schema file for D8.
- Remix Builder wiring (`drive` feature, actions, `.mcp.json`) after D6.

## 2026-12-07 — The floating dropdown (WP-UIK-SELECT)

### Done

- The dropdown's list is an overlay child of the field (UIK-242): it floats, is at least as wide as the field, is twelve rows tall at most, scrolls, flips above near the bottom, escapes scroll views and closes on a page scroll, a press elsewhere, a resize and the window losing the focus. The combo box now controls a `ListBox` and names its `active_descendant`.
- Goldens: `widgets/dropdown-open` re-taken (the list floats; the accessibility tree changed), new `dropdown-open-near-bottom`, `dropdown-long`, `dropdown-in-scroll`, `dropdown-rtl`.

### Not verified

- A real window: nothing ran outside the headless harness. Alt+Down, F4, Page Up and Page Down, a type-ahead timeout, press-drag-release and the tick are not built, and the list is not a popup surface, so it cannot leave the window.

### Next

- Remix Builder drops nothing yet: it still owns `open`. Widget-owned `open` needs a core event that reaches an overlay's parent when the overlay is dismissed.

## 2026-12-07 — Wrapping grid and cards with footers (WP-UIK-LAYOUT)

### Done

- `Track::Fill`, `wrap_grid` and `card_footer` / `card_with_footer` (UIK-241); layout tests and the goldens `widgets/card-grid`, `card-grid-narrow`.

### Not verified

- The gallery's Forms page has no card grid section (it would move every Forms golden). Nothing was run on Windows, macOS or a real desktop session.

### Next

- WP-UIK-SELECT; Remix Builder's Start page adopts the grid and footer.

## 2026-12-07 — Overlays for pop-up lists (WP-UIK-OVL)

### Done

- Overlay options (UIK-240): `match_target_width`, `max_height`, `fit_to_room`, `close_on_target_hidden` and `close_on_window_inactive`; a wheel or key that an overlay does not take no longer bubbles to the page beneath it.
- Tests: `crates/lintel-core/tests/overlay.rs` and unit tests in `overlay.rs`; no golden changed.

### Not verified

- `Overlay::surface` (an overlay shown as a popup surface) is not built. Nothing was run on Windows, macOS or a real desktop session.

### Next

- WP-UIK-LAYOUT, then WP-UIK-SELECT moves the dropdown onto these options.

## 2026-12-06 — Pictures, window icon and focus regions (feat/images-icon-focus)

### Done

- Pictures (UIK-231, UIK-232): `Image::from_rgba8`, `ImageFilter` (smooth with an exact area average when shrunk, or nearest), `Item::Image` carries the filter, `DisplayList::image_with`, `PaintCx::image` and `image_with`, and the `Picture` widget. Both backends share the averaging, so goldens are deterministic and the GPU follows within the parity metric.
- Gradient fill from a widget (UIK-233): `PaintCx::fill_linear_gradient` and `fill_brush`.
- Window icon (UIK-234): `WindowConfig::icon`, `WindowIcon` and `ChildSpec::icon`; the app id was already a setting and is documented against the desktop file.
- Focus regions (UIK-235, UIK-236): `Element::region`, F6 and Shift+F6 in core, `Command::FocusRegion`, landmarks in the accessibility tree.
- Tests: the scene goldens `scene/pictures`, `crates/lintel-test/tests/picture.rs` and `regions.rs`, unit tests in `lintel-scene` and `lintel-core`; no existing golden changed. The gallery example `pictures` shows all of it on a real window.

### Not verified

- Windows (the icon and the shell build were not run there), Wayland (the icon comes from the desktop file, not tested), a screen reader on the landmarks, and the GPU backend on a real window (the shell still draws on the CPU).

### Next

- A picture slot on `DialogSpec`, a path-aware SVG master parser and stroke caps and joins on `PaintCx::stroke` are in the Remix Builder request and not done here.

## 2026-12-04 — Ribbon refinement, the About window and the wordmark header (WP-UIK-RIBBON-ABOUT)

### Done

- The ribbon looks like Folio's (UIK-221): a 32 px tab row (28 compact) of 26 px pill tabs with no underline and one hairline under the whole ribbon, a 24 px File button, a segmented Easy and Expert radio switch, 11 px group labels, large labels that wrap to two lines, 22 % pressed toggles, 0.55 disabled buttons, 30 px classic buttons.
- Tooltips (UIK-220, `tooltip.rs`): name, shortcut chip, description and the reason a control is off; 450 ms, 60 ms when warm; `tooltip()` wraps any element and the ribbon's buttons carry them. The gallery's buttons have shortcuts and descriptions, and Reset form says why it is off.
- The ribbon fits its width (UIK-224): labels first, then groups fold into a button with a drop-down, then the rest move under More. `App::width_changed` is the only core change.
- The File button reports its corner and the gallery drops a File menu from it (UIK-222). A folded ribbon floats its panel with a Pin button, and a chevron folds and opens the ribbon (UIK-223). Roles, `end_slot` and `icons_only` (UIK-225).
- The About window (UIK-229, `about.rs`) with the segmented switch (UIK-227): swaying, draggable art, name, tagline, a version chip that copies, About, Credits and Licence panes, links and a footer. The gallery's About entries open it.
- The app menu's header is the Lintel lockup (UIK-228, `assets/wordmark.svg`, `AppMark::Wordmark(master)`).
- Tests: `crates/lintel-test/tests/ribbon.rs` (sizes, tooltips, fit, folded panel, end slot, icons only, roles), `tooltip.rs`, `apps/gallery/tests/about.rs` and `ribbon.rs`, `crates/lintel-core/tests/width.rs`. Goldens were regenerated in the pinned Docker image.

### Not verified

- A real desktop's pointer and tooltip timing, a screen reader on the new roles, Windows, and the About window's drag on a touchscreen. Link opening (`xdg-open`) was not exercised. A narrow window under about 380 px clips the tab row (the ribbon does not fit that row).

### Next

- What UIK-226 lists: keyboard entry into the panel, one Tab stop across it, press without taking focus (needs core), the select, stepper and colour controls, and the ribbon glyph set. The About art's click callback. A real resize event with a shell-side check of `App::width_changed`.

## 2026-12-04 — Gallery fixes: scrolling, title, app menu, window menu (WP-UIK-GALLERY-FIXES)

### Done

- Every page scrolls (UIK-205). The cause was core's `stack` cell (`1fr` grows to its content), so the page grew the window and cut off the status bar; it is `minmax(0, 1fr)` now. The scroll view's scrollbar drags (thumb and track), a held press follows the pointer out of the widget, and unhandled scrolling keys reach the page before anything has the focus.
- The title bar names the view; the window manager's title is "<view> — Lintel gallery" (UIK-206).
- The app menu is Folio's and Fizz Level Studio's shape: header with the Lintel icon (`assets/icon.svg`) and name, headings over groups, ticks for switches, About and Quit at the foot (UIK-207). `AppMark::Wordmark` is the seam for the follow-up.
- The window menu is the system menu of a window and the default right click on the title bar (and on the merged menu bar row), with Alt+Space (UIK-208). Size, Move to workspace and, off Windows, More options… are dimmed because the shell cannot do them yet. It is an overlay now and places itself.
- Menu bar titles have Folio's padding, symmetric in both directions (UIK-209).
- Tests: `apps/gallery/tests/fixes.rs` (wheel, keys, thumb and track on every page; the title; the app menu's order; the window menu from every style, the merged row, Alt+Space, a dimmed item and the Menus page button), unit tests for the title padding and the window menu model; goldens for the scrolled Chrome page, the flat app menu and the window menu.

### Not verified

- Touch scrolling (core has no touch events). A real GNOME session and the owner's scale. The window menu's "More options…" on Wayland (the shell has no `show_system_menu` there yet).

### Next

- The shell: `show_system_menu` through winit's Wayland `show_window_menu`, and `WindowAction`s for Size and Move to workspace. The follow-up package refines the header (wordmark), the ribbon and the About dialog.

## 2026-12-04 — Menus as popup surfaces (WP-UIK-POPUPS)

### Done

- A popup seam in core and the widgets (UIK-210): `PopupSpec`, `PopupFrame`, `PaintCx::popup`, `Event::PopupPlaced` and friends; the menu layer takes the popup path when the shell says it can, and the drawn path (every golden, every test that does not ask) is unchanged.
- Wayland `xdg_popup` with positioner, grab, shadow margin, fractional scale and cursor shape, on the CPU and GPU presenters, nested submenus as chained popups, the window keeping the keyboard focus (UIK-211, UIK-212, a second small winit patch).
- X11 override-redirect and Windows tool-window popups (UIK-213), a macOS placeholder (UIK-214).
- Window menu interfaces (UIK-217): `ShowSystemMenu` on Linux, `StartResizing` (Windows), capability queries.
- Tests: core and shell unit tests, `lintel-test/tests/popups.rs`, `scripts/shell-linux/popups.sh` (headless mutter, both presenters, scale 1 and 1.25). Evidence in `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-POPUPS/`.

### Not verified

- A real GNOME, KDE or wlroots session, Windows, macOS. The Windows and macOS code compiles and was not run. `OWNER-CHECK.md` lists a five-minute check.
- X11 popups ran only in mutter's Xwayland (CPU and GPU, open, hover, choose, Escape); not on a real X server with another window manager, and with no pointer grab (UIK-213).
- The window menu's More options on Linux sent `xdg_toplevel.show_window_menu` and the compositor did not object; headless mutter has no shell to draw the menu.

### Next

- Dropdown lists and tooltips on the seam (UIK-215); an X11 pointer grab; per-pixel alpha on Windows.
- Size and Move to workspace on Linux have no protocol (UIK-217); touch events in core are a follow-up.

## 2026-12-04 — Window shadows and the Wayland clipboard (WP-UIK-SHADOW-CLIP)

### Done

- Real window shadows on Wayland (UIK-202, UIK-203, UIK-204): a transparent 24 px margin with a libadwaita-style shadow around a 12 px rounded frame, on both presenters. The GPU surface uses premultiplied composite alpha; the CPU frame goes out as an `ARGB8888` `wl_shm` buffer (softbuffer only does XRGB). The xdg window geometry is the frame (winit is vendored with a small patch for it), the opaque region is the frame less its corners, the input region is the frame plus 8 px, and the margin goes while maximised, fullscreen or tiled. `Target::origin` draws the frame inside the margin in the one display list, so the goldens do not change.
- The Wayland clipboard is the default on a Wayland window (UIK-195): smithay-clipboard on the window's connection, arboard through Xwayland only as the fallback for a read it cannot answer. The earlier "selection is empty" was the test driver ending its input session. Pastes read on a thread with a 2 s limit. `CLIPBOARD-RESEARCH.md` has the protocol, focus, serial and toolkit notes.
- A macOS placeholder half (UIK-194) and `docs/macos.md`; it compiles for `aarch64-apple-darwin`, never run.
- Tests: `scripts/shell-linux/wayland.sh` (shadow, geometry, maximise, tile, resize from the shadow, on the GPU and the CPU presenter, 24 checks), `scripts/shell-linux/clipboard.sh` (copy and paste both ways against `wl-copy` and `wl-paste`, 5 checks), four composition tests in `render.rs`, and the new hit-test cases.

### Not verified

- A real GNOME session, the owner's 1.5x scale (1x and 1.25x were checked; 1.5x is not offered by the headless mutter), and Firefox or GTK as the other clipboard side (`OWNER-CHECK.md`).
- A paste from a source that never writes (the 2 s limit is by reading the code), image paste (text only), two Lintel windows copying between each other, KDE and wlroots compositors.

### Next

- Windows and X11 windows have no shadow of their own (Windows draws its own; X11 could use an ARGB visual with a compositor, which was left alone).
- Image paste needs more than smithay-clipboard 0.7.
- The gallery's window styles (the other package) can read `WindowConfig::shadow_margin` to turn the shadow off.

## 2026-12-03 — The log view's parity (WP-UIK-PARITY-LOG)

### Done

- Why the log goldens failed (UIK-192, resolved by UIK-193): not a defect. Both backends place the glyphs identically; they antialias glyph edges differently, as on every text page (about one edge pixel in six differs by more than 2). The log is nothing but small text, so its `d > 2` share reaches 2.0% to 2.6% against 2%, with no pixel over 64, `d > 16` at most 0.13% and the same numbers on both RADV adapters, llvmpipe and Docker lavapipe. Its mean (0.88 to 0.92) is the translucent `bg-code` ground rounding by one level over the whole frame, which UIK-120 already covers.
- The parity metric counts edge pixels and, for the pages in `DENSE_TEXT_PAGES` (`progress/log-`), sets the `d > 2` limit at 0.30 of the edge share, between 2% and 4%. Every other page, and every other limit, is unchanged. `make parity` passes on the integrated GPU, the discrete GPU and llvmpipe, `make parity-docker` passes on lavapipe, and the CPU goldens are byte-identical in Docker.

### Not verified

- A Windows adapter (WARP) and a GL adapter. The mean has 1.1x headroom on the log pages (0.918 against 1.0), the thinnest margin in the metric.

### Next

- A dense text page added later joins `DENSE_TEXT_PAGES`.

## 2026-12-03 — Linux appearance and shell follow-ups (WP-UIK-16, WP-UIK-SHELL2)

### Done

- Linux appearance (UIK-176, UIK-177): scheme, accent, contrast, reduced motion, text scale, button layout and title bar actions from the portal, then gsettings, KDE's files and xfconf, with change notification (`dbus-monitor` on the portal, `gsettings monitor`, `xfconf-query -m`, a poll of KDE's files) and defaults when nothing answers. `Appearance::high_contrast` is new in core.
- Windows appearance changes (UIK-178): registry change notification on the theme, DWM, accessibility and desktop keys.
- Modifier changes reach core (UIK-179): Shift-click and Ctrl-click work in a real window.
- GPU frames are presented in a real window (UIK-180): attach, draw, blit, fall back to the CPU with a softbuffer surface made late, `auto` refuses software adapters, dialogs draw on the CPU.
- The title bar's `start` slot holds `Menus::app_button` under `Menus::host`, and `TitleBar::appearance` takes the desktop's layout and actions live (UIK-181). The shell also gives each frame the current theme's ground and follows the system for the default theme.
- Tests: 30 unit tests of the Linux reader and watcher from fixtures and fake tools; the X11 window script on `--renderer cpu` and `gpu` (22 checks each, with real pointer and key input in headless mutter, the app menu by pointer and F10, Shift and Ctrl clicks); a script that destroys the GPU device in a real window; a script that changes a stand-in portal's scheme, accent, layout, text scale, motion, contrast and double-click action live. Evidence is in `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-16/`.

### Not verified

- A real GNOME or KDE session (the owner check in the evidence folder), a Wayland window on the GPU path, Windows 11 with a real appearance change, a transparent GPU surface for the shadow margin, and the GL adapter presenting to an X window (it cannot, and the window falls back to the CPU).

### Next

- A transparent GPU surface so the Wayland shadow margin can come back on the GPU path (UIK-180).
- One GPU device shared by the main window and its dialogs.
- Gallery pages and `make` targets for the new window scripts (the Makefile belongs to WP-UIK-14).

## 2026-12-03 — Gallery, evidence and gates (WP-UIK-14)

### Done

- `apps/gallery` is a library and a binary (`lintel-gallery`, UIK-186 to UIK-190): seven pages (window chrome, form controls, menus, lists and navigation, progress and log, toasts, dialogs and file picker) showing every widget at rest, disabled and invalid with the first of each live; the View menu switches the theme (four), language (en-CA, en-XA, ar-XB, ar), scale and renderer by starting the window again (UIK-188); the same switches on the command line. See `docs/gallery.md`.
- Goldens: `apps/gallery/tests/pages.rs`, 19 tests, `tests/golden/gallery/`: every page at 1x and 2x with its tree, at 1x in en-XA and ar-XB, four pages in three more themes, the open menus, toasts, context menu and changed states. They run in `make goldens` (host, then the pinned image) and in `make parity` (every frame on the GPU backend).
- Gates: `xtask size` is real (UIK-187: 17,152,344 bytes default, 11,318,032 bytes CPU-only on Linux; budgets 21,504,000 bytes and the 12 MiB ceiling); `make goldens` is real; `make validate` includes goldens and parity; CI has the log view and lists budget jobs, the real goldens job and a Windows size job. SPEC.md's stale sections, `docs/testing.md` and `docs/architecture.md` are current.
- Windows cross-check: the gallery's page tests, cross-built with `cargo xwin` and run under Wine, match the Linux goldens byte for byte; release EXEs measured for the size budgets. The Windows 11 VM was in use by another agent, so there is no VM run.
- Evidence: `scripts/shell-linux/gallery.sh` drives the binary in headless mutter with real input and checks the pages, switchers, toasts, dialogs, menus and the pretend build; the screenshots are in `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-14/`.
- Found: a long label widens the whole window under the layout engine (UIK-189); the first size measurement showed the CPU-only build was not CPU-only, because the harness crate carries the GPU backend (UIK-186).

### Not verified

- See the status sheet in the evidence folder for every package's open items. This package adds: the CI jobs have not run on GitHub; the gallery's frame time and start time are not measured (no bench of the gallery itself); a GPU frame is not shown in a real window (the shell draws it on the CPU); the scale switch is X11 only; Windows 10; a screen reader on any page.

### Next

- The shell and core owners decide UIK-188's request (an app command for theme, direction and scale), after which the switchers change the open window.
- Core wraps a label at the width it is given (UIK-189), then `TEXT_WIDTH` goes.
- `lintel-text` gets a glyph-drawing adapter (UIK-186) and the harness and the gallery drop their copies.

## 2026-12-03 — Dialogs and file picker (WP-UIK-13)

### Done

- `dialog.rs`, `file_picker.rs` and `dialog_window.rs` (UIK-160 to UIK-166): information, About, confirmation and destructive confirmation dialogs and a frame for form dialogs; a path field with Browse; modal dialog windows with one answer each, the focus on the default button, the owner window and a disabled parent on Windows, and `rfd` file dialogs on a thread of their own.
- Tests: 18 in `lintel-test/tests/dialogs.rs` with PNG goldens at 1x and 2x (three themes, `ar-XB` and `ar` mirrored), accessibility goldens, Escape, Enter, Tab-wrap and click answers; 4 unit tests in `dialog_window.rs`; `scripts/shell-linux/dialog.sh` (16 checks with real input in headless mutter, `LINTEL_X11_TEST=1`).
- Fixed in the shell: synthetic key presses are not typed (UIK-164), so Enter on a dialog's OK no longer presses the parent's focused button.
- Windows: `cargo check` and `clippy` on `x86_64-pc-windows-msvc`; and the Windows 11 VM run (`scripts/windows/dialogs-check.ps1`): the dialog opens owned by its parent, the parent is `WS_DISABLED` while it is open and enabled after Enter, and the answers arrive.

### Not verified

- The Windows parent ignoring a click and the Tab wrap, Narrator and Orca, a chooser opened through a real portal or the Win32 dialogs, the chooser being modal to one window (it has no parent yet), a Wayland session.

### Next

- Core follow-up: a way to set the first focus (UIK-165), and a description line in `a11y::dump` so the goldens cover the dialog's description.
- WP-UIK-14 shows the dialogs on gallery pages.

## 2026-12-03 — Core gaps (WP-UIK-CORE2)

### Done

- A frame clock (UIK-167, UIK-168): `Runtime::advance`, `request_frame`, `anim::AnimCx` with `animate` and `cycle`, `Command::RequestFrame`, reduced motion; the shell passes the time in; `ProgressBar::clocked()`.
- `PaintCx::measure_text` and a title that ends in an ellipsis (UIK-169); window state in `AccessCx`, so the maximise button names itself Restore (UIK-170).
- Assertive announcements for error toasts (UIK-171).
- The appearance event and `App::appearance_changed` (UIK-172), delivered once from the shell's `app.rs`.
- The overlay layer, focus on open and restore (UIK-173, UIK-174); menus and toasts migrated (UIK-175).

### Not verified

- A real window: the frame clock's pacing against a compositor, the appearance event from a real desktop, assertive speech with a screen reader.
- The dropdown's list still sits in the field's box (UIK-175 has the proposed interface).

### Next

- A change notification for appearance in each shell half, and the Linux reader (WP-UIK-16) filling the button layout.
- The dropdown popup on the overlay layer, with re-taken goldens.

## 2026-12-03 — Progress, log view and toasts (WP-UIK-12)

### Done

- `progress.rs`, `log_view.rs` and `toast.rs` (UIK-138 to UIK-146): determinate and indeterminate bars (four tones), a phase list, a shared-buffer log view (virtualised, follows the tail, selects lines and copies, colours warnings and errors) and toasts composed over the window with an action, a dismiss button and a queue the app ticks. `progress::ticker` is the app-side clock until core has one.
- Tests: 28 in `lintel-test/tests/progress.rs` with PNG goldens at 1x and 2x (afterglow, light and dark sheets, an ar-XB mirrored sheet, the log and the toasts), accessibility goldens, keyboard and pointer tests, a log streamed through a `Proxy`, and the announcements core speaks. `make log-budget`: 100,000 lines append in 22 ms, scroll at about 5 ms a frame, 33 lines a frame stream at about 6 ms.
- `a11y::dump` prints `now`, `min` and `max` for nodes that have them.

### Not verified

- A real window (no shell run), Orca and Narrator, a build's output streamed from a real `rl`, GPU parity of the new pages, the toast layer's corner margin (its small area takes pointer events), pause on hover for toasts, character-level selection and a find box in the log.

### Next

- WP-UIK-14 shows these on gallery pages and adds the CI gate for `make log-budget`.
- Core follow-ups: a frame clock (to retire `ticker`), an assertive announcement for error toasts, the overlay layer in UIK-137.

## 2026-12-03 — Lists and navigation (WP-UIK-11)

### Done

- `list.rs`, `selection.rs`, `filter.rs`, `tabs.rs`, `sidebar.rs` and `scroll.rs` (UIK-149 to UIK-159): the virtualised list in single, multi and check modes, the tree, the filter, tabs, the sidebar with step states and the scroll view.
- Core additions the lists needed (UIK-151): `Event::ModifiersChanged`, `EventCx::modifiers`, `PaintCx::scroll_info`, and the harness's `click_with`.
- Tests: 28 in `lintel-test/tests/lists.rs` (keyboard, pointer, filter, tree, tabs, sidebar, scroll, goldens at 1x and 2x, light, dark and right-to-left samples, accessibility goldens with set positions), selection and type-ahead logic in `selection.rs`, and `make lists-budget` (10,000 rows, wheel p95 0.08 ms, selecting p95 0.65 ms).
- Evidence is in `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-11/`.

### Not verified

- A real window: the shell does not send modifier changes yet, so Shift-click and Ctrl-click work only in the harness (UIK-151). Orca and Narrator reading the lists. Dragging the list's scrollbar thumb outside the list. Long labels (they are clipped, UIK-158).

### Next

- The shell sends `Event::ModifiersChanged`.
- Core: `PaintCx::measure_text` so row text can end in an ellipsis; a scrollbar the scroll view can drag.

## 2026-12-03 — Window chrome (WP-UIK-8)

### Done

- Step 0: the shell presents through `lintel-render` (UIK-125); the stand-in is gone.
- `window_buttons.rs`, `title_bar.rs`, `window_menu.rs`, `status_bar.rs` and `assets/icons/window-*.svg` (UIK-126 to UIK-133): the title bar with start, centre and end slots, four controls styles, button layouts (GNOME and KDE readers), title bar actions, the window menu, focus dimming, a status bar.
- Tests: 37 in `lintel-test/tests/chrome.rs`, with 48 style goldens, hover, focus, menu, layout and accessibility goldens; the exact-centre test; keyboard navigation of the menu.
- Real windows: `scripts/shell-linux/chrome.sh` on headless mutter (all checks pass) and the Windows 11 VM (snap flyout over our maximise button, maximise, restore, double click, drag). Evidence is in `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-8/`.

### Not verified

- Transitions (no frame clock), title ellipsis, Narrator and Orca, the Wayland session, a physical mouse on Windows, our window menu on Windows (the system's menu answers a right click there), the status bar's rounded corners over a transparent margin.

### Next

- Core follow-ups: `PaintCx::measure_text`, window state in `AccessCx`, a frame clock, focus on open.
- Wire the system-appearance reader's button layout and actions into `TitleBar`.

## 2026-12-03 — GPU backend and parity checks (WP-UIK-17)

### Done

- `lintel-render::gpu` (UIK-119): vello 0.12.0 on wgpu 30.0.2, adapter order and `auto`'s hardware-only rule, `probe_gpu` and the `gpu` arm of `create` for real, a window surface (`attach_window`, `present`), readback, and `RecoveringBackend` for device loss (tested by destroying the device).
- The display list translates item for item as the CPU backend draws it (UIK-122). A vello 0.12 defect (the image atlas thrown away in a frame with no gradient or image) is worked around and has a test.
- Parity (UIK-120, UIK-121): every golden page is also drawn on the GPU when `LINTEL_GPU_PARITY=1`; 169 comparisons pass on an integrated GPU, a discrete GPU, llvmpipe and Docker lavapipe, with the same worst page each time. The tolerance is recalibrated from that data.
- `make parity`, `make parity-docker`, `make gpu-budget`, `scripts/parity-docker.sh`, the `GPU parity` job and the WARP job (UIK-123). Frame time and size (UIK-124).

### Not verified

- Windows GPU and WARP (the VM has none; the job has never run), the CI jobs on GitHub, a real window through `attach_window` (no shell calls it yet), GL, and device loss from a real driver reset.
- The gallery's own frame time: the budget is measured on a synthetic busy window.

### Next

- WP-UIK-6's shell swap: `lintel-shell` builds `GpuBackend` and `RecoveringBackend` for a window, attaches it, presents after each frame and changes presenter when `kind()` turns to `Cpu`.
- Run `make parity` on a Windows machine with a GPU, and `make gpu-budget` on the owner's adapter.

## 2026-12-03 — Menus (WP-UIK-10)

### Done

- The menu model (`MenuModel`, `Menu`, `MenuItem` with check and radio kinds, separators, submenus, shortcuts, mnemonics), declared once and shown by the menu bar and the app menu's flat list (`menu_model.rs`, `menu_bar.rs`, `app_menu.rs`), a context menu (`context_menu.rs`) and the shortcuts table and host with F10, a lone Alt and Alt-letter (`shortcuts.rs`). The open menu draws in a window-sized layer (`menu_popup.rs`, UIK-134 to UIK-136); the overlay core should grow is proposed in UIK-137.
- Goldens in `tests/golden/menus/` at 1x and 2x (bar, File with a submenu, Edit, View with ticks and dots, the app menu, a context menu, a clamped context menu, light and dark samples, an Arabic mirrored menu) and accessibility goldens. Keyboard and pointer tests walk every menu, mnemonics, type-ahead, shortcuts, focus return and right-to-left keys (`crates/lintel-test/tests/menus.rs`).
- The catalogue gained the menu strings (`menu.*`) and sample menu labels (`menus.*`), with an Arabic sample.

### Not verified

- A real window: input from the shell, a screen reader reading the open menu, and the focus handover with the shell's focus events (the harness stands in).
- A menu taller than the window (it is pulled inside and clipped; there is no scrolling), and mnemonics in scripts other than Latin and Arabic.

### Next

- WP-UIK-8 plugs `Menus::app_button` into the title bar's `start` slot and the app builds its root with `Menus::host`.
- When core grows the overlay layer (UIK-137), the layer and the dropdown list move into it.

## 2026-12-03 — Form controls (WP-UIK-9)

### Done

- Button (primary, secondary, danger, ghost), text field, checkbox, radio group, switch, dropdown, heading, card, badge and separator in `lintel-widgets`; `label` re-exports core's `Label` (UIK-114 to UIK-118).
- The text field edits, selects, scrolls, copies and pastes through core's commands, shows IME composition, and follows what is on screen in right-to-left text.
- Goldens in `tests/golden/widgets/`: each control at rest, hover, focus, pressed, disabled and invalid at 1x and 2x, a sheet in three themes and in `ar-XB`, text field cases in `ar`, `ar-XB` and `en-XA`, and accessibility trees. Keyboard tests are in `crates/lintel-test/tests/forms.rs`.

### Next

- WP-UIK-11 (lists and navigation) and WP-UIK-12 (progress, log view and toasts) build on these.
- When core grows an overlay layer, the dropdown list floats (UIK-115).

## 2026-12-03 — Join-up fixes between waves 4 and 5 (WP-UIK-GAPS)

### Done

- The Windows half is wired into the shared loop (UIK-97): `WindowsPlatform` implements `WindowHooks`, `Chrome::attach` runs on every window and `WindowsControls` replace winit's for window actions. `lintel_shell::run` starts an app on either system.
- `Appearance` has `accent: Option<[u8; 3]>` (UIK-98), filled on Windows.
- `appearance_defaults_to_no_preference` is skipped on a Windows desktop.
- `Command::Announce` is a polite live region in core's tree (UIK-99); a screen reader that connects again is sent the whole tree (UIK-100). Tests in `lintel-core/tests/announce.rs`.
- The core speed budget is a gate, `make budget`, in `make validate` and CI (UIK-101); the header check has no exemption list.
- The GPU backend is required for v0 (UIK-102).

### Not verified

- A real window on Windows with the shared loop (checked: cross-compile, clippy and the lib tests under Wine; the VM was not used). Appearance changes reach no core event yet.
- Announcements and reconnect with Orca, Narrator or an AT-SPI client.

### Next

- WP-UIK-6 merges: swap `standin.rs` for a presenter over the renderer, on both halves (done in WP-UIK-8's first step, UIK-114).
- Run the shared loop on the Windows VM when it is free (the probe example is a Windows build target).

## 2026-12-03 — Windows platform shell (WP-UIK-15)

### Done

- `lintel-shell/src/windows/`, hardened from the spike's code (UIK-80 to UIK-89):
  - `geometry`: the title bar's hit test in logical pixels (resize bands and corners, the maximise button, the native caption, interactive areas, mirrored for right-to-left), unit-tested at every scale.
  - `chrome`: `Chrome::attach(hwnd, layout)` subclasses the window: `WM_NCHITTEST` with `HTMAXBUTTON` for the Windows 11 snap flyout, the system resize codes on every edge, `HTCAPTION` over the empty title bar, non-client presses on the maximise button turned back into client mouse messages, and appearance change notification. Per-window state, no global hook.
  - `controls`: `WindowsControls` implements core's `WindowControls` with system commands (minimise, maximise and restore, close, drag, always on top, the window menu).
  - `appearance`: light or dark, accent, reduced motion and text scale, read in two steps so the rules are tested without a registry.
  - `dpi` and `console`: per-monitor v2 checks, and `attach_parent_console` for `windows_subsystem` builds.
- `scripts/windows/`: the VM runner (`vm.sh`, `run-checks.sh`, `input.ps1`), the UIA dump and golden, a UIA Invoke script, and `harness/`, a small winit app that stubs the renderer.
- Verified in the Windows 11 VM: styles kept, rounded corners and shadow, native drag and double-click maximise, resize on every edge (the right edge by direct hit test and by a real drag), Aero snap, Win+arrow, the snap flyout and a zone choice, the three buttons, light and dark, accent, text scale and reduced motion changing live, the UIA tree and an Invoke. Evidence is in `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-15/`.
- A defect found and fixed: re-arming leave tracking while the flyout held the pointer looped 28,000 messages and starved the click (UIK-84).

### Not verified

- Windows 10 1809 (no machine): square corners, no snap flyout.
- A physical mouse, touch and pen. A real GPU. Per-monitor changes: the VM has one monitor.
- Narrator reading the buttons (manual), and right-to-left button placement on a real window.
- `tests/platform.rs` asserted no theme preference, which fails on a Windows desktop (guarded with `cfg(not(windows))` by WP-UIK-GAPS).

### Next

- The orchestrator adds the accent colour to `Appearance` (UIK-86) and wires `Chrome::attach` and `WindowsControls` into `window.rs` and `app.rs`.
- WP-UIK-8 (window chrome) styles the title bar and uses the layout's button width.

## 2026-12-03 — Linux platform shell (WP-UIK-7)

### Done

- `lintel-shell` cross-platform core: `app::run` (a winit loop that feeds core pointer, keyboard, wheel, input method, clipboard, focus and maximise events, applies core's commands, bridges AccessKit through `accesskit_winit`), `WindowHooks` for what differs by operating system, `window` (the shadow margin, resize hit-testing, the `Presenter` seam), `proxy` (`ShellProxy` over `EventLoopProxy`), `ime`, `clipboard` and `child` (child windows, the `Host` trait, the modal stack).
- The Linux half: `LinuxPlatform` as `WindowHooks` (Wayland `app_id`, X11 class and window type), the clipboard (arboard, and smithay-clipboard on pure Wayland), file dialogs through the XDG portal (`rfd`, no GTK), and a stand-in presenter (UIK-91) until `lintel-render` can put pixels on a window.
- The `probe` example, and scripts that drive it with real input in a private headless mutter: `scripts/shell-linux/{session,x11,wayland}.sh`, `tests/x11.rs` (set `LINTEL_X11_TEST=1`).
- Decisions UIK-77 to UIK-79 and UIK-90 to UIK-96 and the Linux shell section of `SPEC.md`.
- Evidence and the owner's list for GNOME and KDE: `~/Documents/Liminal HQ/Rust UI toolkit/WP-UIK-7/`.

### Not verified

- Real GNOME or KDE, fractional scale, a real input method, a screen reader, the file chooser portal, the pure Wayland clipboard (it fails in the headless mutter).
- The soft shadow and a transparent surface: the stand-in's softbuffer presents XRGB (UIK-46), so the margin is exercised only by geometry (`LINTEL_STANDIN_MARGIN=1`).
- Windows: `cargo check --target x86_64-pc-windows-msvc` passes; nothing runs.

### Next

- WP-UIK-6 merges: write one `impl Presenter` over its CPU backend and delete `standin.rs` (UIK-91).
- WP-UIK-15 (Windows platform shell) implements `WindowHooks` for `WindowsPlatform` and calls `app::run`.
- Core: `Command::Announce` and describing the tree again after a screen reader reconnects (UIK-96); the title bar's double-click and cursor shapes (UIK-75).
- WP-UIK-8 (window chrome) uses `WindowAction::StartDragging`; WP-UIK-13 (dialogs) builds `ChildRequest`s.

## 2026-12-03 — CPU renderer and test harness (WP-UIK-6)

### Done

- `lintel-render`: `CpuBackend` draws a display list into a vello_cpu pixmap in two modes (golden: f32 pipeline, baseline SIMD, single threaded; fast: u8 pipeline, best SIMD), with fills, strokes, gradients, glyph runs, images, nine-slice images, clips and opacity layers. `cpu::Presenter` shows a frame through softbuffer. `Frame`, `Target::from_logical` and `Backend::read_frame` are new (UIK-103 to UIK-105).
- The nine-slice shadow images (`ShadowSpec`, `ShadowCache`), made with integer arithmetic only, so they are identical on every machine (UIK-106, UIK-107).
- The backend choice: `RendererChoice`, `GpuProbe`, `choose` and `create`, with `auto`, `cpu` and `gpu`. The GPU half is a stub until WP-UIK-17 (UIK-109).
- `lintel-test`: `Harness` (build an app with real text, script pointer, wheel, keyboard, Tab and text input, find widgets by accessible name, `assert_png(name, scale)`, `assert_a11y(name)`), `golden` (PNG and text goldens, `LINTEL_UPDATE_GOLDEN=1`, failure artefacts), `parity` (the UIK-25 metric and heat maps) and `SharedText` (UIK-110 to UIK-113).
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

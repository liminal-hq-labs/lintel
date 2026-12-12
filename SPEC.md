# Lintel specification

The source of truth for Lintel's behaviour. A change that alters behaviour updates this file in the same change. Sections marked "Not built yet" describe the contract the work packages build to.

## Purpose

Liminal HQ's apps are Tauri and React today. Lintel is a native Rust toolkit for small desktop apps in the Liminal HQ style, so an app such as the ReactOS remix builder can ship as one native binary with the shared chrome, deterministic tests and a screen-reader tree, on Linux and Windows from the same code.

## Users and scenarios

- An app author builds an Elm-style app (`update` and `view`) from Lintel's widgets and gets the title bar, menus, theme and locale handling for free.
- A tester renders any gallery page headless on the CPU backend and compares it with a committed PNG, byte for byte, at 1x and 2x.
- A user on a machine with no usable GPU gets the CPU backend automatically, with one log line saying why.
- A user of a screen reader tabs through every window and hears each control's name and state.
- A translator reads one catalogue file and sees every string, with a note for each.

## Non-goals

- macOS in v0. When it comes, native traffic lights sit in their platform position in the real app; illustrated art never shows them.
- Web, mobile and touch.
- Rich text, multi-line text editing (except the log view) and high-contrast themes in v0.
- Publishing to crates.io. The Studio stays React and Tauri in v0.
- A third GL-only backend (vello_hybrid) in v0.

## Components

| Crate | Role |
| --- | --- |
| `lintel-tokens` | Resolved themes and semantic roles from the vendored design-system export |
| `lintel-i18n` | `t()`, `tn()` and `UiText`, generated keys and pseudo-locales |
| `lintel-scene` | The display list: shapes, text runs, images, clips and layers |
| `lintel-text` | parley and fontique behind core's `TextMeasure` trait, with the bundled fonts |
| `lintel-core` | The app loop, element tree, events, focus, layout (taffy) and AccessKit tree |
| `lintel-render` | The `Backend` trait with a CPU backend and a GPU backend, and the backend choice |
| `lintel-widgets` | The widgets and the window chrome |
| `lintel-shell` | The `Platform` trait with a Linux half and a Windows half |
| `lintel-test` | The headless harness |
| `apps/gallery` | The demo gallery (`lintel-gallery`, a library and a binary): every widget on seven pages, with theme, language, scale and renderer switchers; the source of the gallery goldens and the evidence shots (see [docs/gallery.md](docs/gallery.md)) |

Dependency rule: everything except `lintel-shell` has no platform dependency. `lintel-render`'s `gpu` feature is on by default; `--no-default-features` gives a CPU-only build.

## Behaviour

### App model

An app implements `update(&mut self, Msg) -> Task<Msg>` and `view(&self) -> Element<Msg>`. The view is rebuilt after each message. Widget state (focus, caret, scroll, open menus) is kept in core, keyed by path and an optional `.key()`. `Proxy<Msg>` is a cloneable sender any thread can post through.

### Rendering

- Core paints into a display list. Both backends draw the same list, so there is one paint path.
- `auto` is the default renderer choice: a low-power hardware adapter if vello starts on it, otherwise the CPU backend. Software adapters (lavapipe, llvmpipe, WARP) count as no GPU under `auto`. `LINTEL_RENDERER=auto|gpu|cpu` or `--renderer` overrides it, and `gpu` accepts a software adapter, which is how CI tests the GPU path.
- A lost GPU device switches to the CPU backend and redraws (`RecoveringBackend`). The GPU backend is vello 0.12.0 on wgpu 30.0.2: low-power adapter, Vulkan then GL on Linux, DX12 then Vulkan then GL on Windows, `WGPU_BACKEND` and `WGPU_ADAPTER_NAME` honoured.
- **What the shell presents today.** The shell draws every choice on the CPU backend and logs that it did (`the shell does not present GPU frames yet`), because a GPU frame is not read back for the softbuffer surface until `attach_window` is wired in. The GPU path is checked headless instead: every golden is drawn again on the GPU backend and held to the CPU golden.
- Committed goldens are CPU f32 PNGs, byte for byte the same on Linux and in the pinned Docker image; the Windows tests job compares them too, and has not run on GitHub. GPU output is never committed; it is compared with the CPU goldens by the parity metric (at most 2% of pixels over 2, 0.3% over 16, 0.01% over 64, mean 1.0; `make parity`).

- **Pictures.** A widget draws an RGBA8 bitmap with `PaintCx::image` or `image_with` (or the `Picture` widget): into any rectangle, under the clips and opacity layers around it, with no tint and the same in every theme. `Image::from_rgba8` takes straight pixels. Smooth (the default) is bilinear at the picture's own size or larger and an exact area average when it is drawn smaller, worked out in device pixels so a 2x display gets more detail; nearest keeps hard pixels. The CPU and GPU backends average with the same code and agree within the parity metric; the CPU result is byte for byte the same on every machine (UIK-231, UIK-232). A widget fills a shape with a gradient through `PaintCx::fill_linear_gradient` or `fill_brush` (UIK-233).

### Linux shell

`lintel_shell::linux::run` opens the app in an undecorated winit window and drives it: pointer, keyboard, wheel, input method, clipboard and accessibility events go to core, and the commands core returns (drag, maximise, minimise, close, always on top, clipboard, quit) are applied to the window. Each frame goes through a `Presenter`.

- **Shadow margin.** On Wayland, when the window can show alpha (a premultiplied GPU surface, or the CPU's own `ARGB8888` shared-memory buffer) and is not maximised, fullscreen or tiled, the window is the frame plus a transparent 24 px margin on every side, and the frame is what core lays out. In the margin the shell draws a libadwaita-style window shadow (a focused window's is darker) around a 12 px rounded frame with a 1 px outline, as GTK and Firefox do (UIK-202). The xdg window geometry is the frame, so the compositor's snapping, tiling and sizes leave the shadow out; the opaque region is the frame less its corners, and the input region the frame plus 8 px, so a click in the rest of the shadow reaches the window behind. The margin goes while the window is maximised, fullscreen or tiled. Everywhere else (X11, Windows, macOS, a presenter without alpha) there is no margin and the frame is square.
- **Resize.** The shell, not the app, finds the edges: with a margin, from 8 px outside the frame to 6 px inside it; otherwise the 6 px just inside the edge; with 12 px corners. A press there starts `drag_resize_window` and never reaches core. Nothing resizes while maximised.
- **Clipboard.** A Wayland window uses the compositor's own `wl_data_device` through `smithay-clipboard` on the window's connection (UIK-195); an X11 window uses `arboard`. A read the Wayland path cannot answer (no input yet, no keyboard focus) falls back to `arboard` through Xwayland when `DISPLAY` is set. `LINTEL_CLIPBOARD=x11|wayland` overrides.
- **Input method.** Allowed while the focused widget takes text; the candidate window follows that widget's box.
- **Child windows.** A dialog is a top-level window of the dialog type with its own runtime, centred over its parent where the window system lets a client place a window (X11). A modal child makes the shell drop its parent's pointer, key and input method events. winit 0.30 cannot parent windows on Wayland, so the compositor decides where a dialog goes there.
- **File dialogs.** `rfd`: the XDG desktop portal on Linux, the Win32 common item dialogs on Windows. `dialog_window::pick_in_background` runs one on a thread of its own and calls back with the path.
- **Dialog windows.** `dialog_window::open` puts an app in a modal child window and reports one answer, or a dismissal if the window closes with none. On Windows the dialog is owned by its parent and the parent is disabled while it is open. A dialog opens with the focus on its default button. Synthetic key presses (a window gaining the focus while a key is held) are not typed.
- **Window icon and app id.** `WindowConfig::icon` (straight RGBA8) is the window's icon on X11 and Windows; children share it unless their `ChildSpec` has one. Wayland shows the icon of the desktop file that matches `WindowConfig::app_id`, which is also the X11 class (UIK-234).
- `LINTEL_SHELL_LOG=1` prints the shell's decisions on standard error.

### Window chrome

Built in `lintel-widgets` (`title_bar`, `window_buttons`, `window_menu`, `status_bar`; decisions UIK-126 to UIK-133). See [docs/window-chrome.md](docs/window-chrome.md). The title bar is 40 px, with start, centre and end slots, GNOME-style controls on Linux and Windows 11 controls on Windows. The window menu is the system menu of a window (Restore, Move, Size, Minimise, Maximise, Always on top, Move to workspace, More options…, Close), the default right click on the title bar and Alt+Space; what the shell cannot do yet is dimmed (UIK-208). Menu items and submenus can carry an icon from the ribbon set, in an aligned column (UIK-252). Menu bar titles carry Folio's padding (UIK-209), and the app menu can lead with the app's mark and name and have headings over its groups (UIK-207). Dialogs are child windows; menus, dropdowns, tooltips and toasts draw inside the window, on core's overlay layer (UIK-173; the dropdown still sits in its field's box). Where the shell shows popup surfaces (Wayland, X11 and Windows; macOS not yet) the open menu's panels are popups of their own that reach beyond the window's frame, and everywhere else, and in every golden, they are drawn inside it (UIK-210 to UIK-217, [docs/popups.md](docs/popups.md)).

### Dialogs and the file picker

Built in `lintel-widgets` (`dialog`, `file_picker`) and `lintel-shell` (`dialog_window`); decisions UIK-160 to UIK-166.

- **Message boxes.** `DialogSpec::info`, `about`, `confirm` and `danger` draw a title bar with only Close, a message, an optional muted detail and buttons at the end, at 420 by 200, 440 by 300, 420 by 220 and 420 by 220 logical pixels. `DialogSpec::custom` frames the app's own content (500 by 420) and takes its buttons from the app.
- **Answers.** Every way out is one `DialogAnswer`: `Button(id)` or `Dismissed`. `confirmed()` is true only for OK and the action button.
- **Keys.** Escape dismisses. Enter presses the focused button, or the default button when the focus is on something that ignores Enter. A destructive confirmation defaults to Cancel. Tab wraps among the dialog's own controls; the parent takes no input while a dialog is open.
- **Names.** The root is an alert dialog (a custom dialog is a dialog), named by its title, described by its message and detail, and modal.
- **File picker.** A path field and a Browse button in a named group. Browse sends the app a message; the app opens the native chooser. There is no in-app file browser.

### Progress, log view and toasts

Built in `lintel-widgets` (`progress`, `log_view`, `toast`; decisions UIK-138 to UIK-146). A progress bar is determinate (a fraction) or indeterminate (a segment at a phase the app advances); a phase list shows steps as waiting, current, done or failed. The log view takes a `LogBuffer` the app appends to, draws only the lines in view, follows the tail until scrolled away, selects whole lines and copies them. Toasts are queued by the app, drawn at the bottom end of the window, announced through core's polite live region, and expire on the app's ticks; errors stay until dismissed. Animation and timers are the app's until core has a frame clock.

### The ribbon, tooltips and the About window

Built in `lintel-widgets` (`ribbon`, `tooltip`, `segmented`, `lockup`, `about`; decisions UIK-220 to UIK-229). The ribbon is Folio's: a 32 px row (28 compact) with a 24 px accent File button, 26 px pill tabs, an Easy and Expert radio switch and a fold chevron, over a 102 px panel (60 compact) of groups with 11 px labels, large buttons (a 22 px glyph over a label of up to two lines) and small ones (three to a column), under one hairline. Folded, a tab click floats the panel over the page with a Pin button. Given the window's width (`App::width_changed`), it drops the labels of small buttons, then folds groups into one button that drops their contents, then moves the last groups under More. Every button has a tooltip (450 ms, 60 ms when warm) with its shortcut, description and, if it is off, the reason. The File button reports its corner so the app can drop its File menu there. Left undone are listed in UIK-226.

The About window (`AboutDialog`, 560 by 700, modal, Close in the title bar, Escape closes) shows art that sways and turns when dragged (still under reduced motion), the app's name and tagline, a version chip that copies the build details, a segmented switch over About, Credits, Licence (and Third-party), the links and the footer. The app menu's header can be a lockup drawn from an SVG master (`AppMark::Wordmark`).

### Lists and navigation

Built in `lintel-widgets` (`list`, `selection`, `filter`, `tabs`, `sidebar`, `scroll`; decisions UIK-149 to UIK-159). See [docs/lists.md](docs/lists.md). One list widget draws, scrolls and describes every row, so 10,000 rows cost what a screenful does; it selects one row, several (Shift and Ctrl ranges) or ticks rows, finds by typed prefix, and shows a tree when rows carry a depth. Tabs have a 2 px accent underline, the sidebar is 220 px with step states, and the scroll view scrolls with the wheel, the keys (also before anything has the focus) and a draggable scrollbar (UIK-205). The app owns the selection, the filter text, what is expanded and which tab or step is chosen.

### Text and locales

Every visible string comes from the catalogue (`UiText`; a literal passed to `UiText::data` fails `cargo xtask check-i18n`). The gallery renders en-CA, en-XA (accented, 30% longer, bracketed), ar-XB (right to left) and the small Arabic sample `ar`; every gallery page has a golden in the two pseudo-locales. Text is shaped by parley with the bundled fonts; no system font lookup by default. A label has no width of its own in layout, so text that may run long is given one (UIK-189), or opts in to wrapping with `Label::wrap` (UIK-264).

### Accessibility

Every interactive widget exposes an AccessKit role, name, state and actions, and the harness fails a test when a focusable node has no name (`assert_a11y`, which also checks every gallery page's tree against a golden). Everything works without a mouse, and focus is always a visible 2 px accent ring. An app marks its sidebar, content and status bar as focus regions; F6 and Shift+F6 move between them and `Command::FocusRegion` jumps to one by name, and each is a landmark in the tree (UIK-235, UIK-236). Orca and Narrator reading the widgets are not verified. See [docs/accessibility.md](docs/accessibility.md).

### The drive interface

An agent or a test can look at a Lintel app and use it through the drive interface (`lintel-drive`, `docs/drive.md`). It is compiled only with the `drive` feature of `lintel-shell` (never in a default or release build; `cargo xtask size` fails when a release binary holds its strings) and runs only when `LINTEL_DRIVE=1`. A local server (a Unix socket in a per-user 0700 folder; loopback TCP on Windows) answers one client at a time that sends the session token from a 0600 session file first. Requests run on the UI thread between frames. Input goes in at Lintel's event boundary and as AccessKit actions, never to the OS, so driving does not move the owner's pointer or focus. There is no eval: the interface offers the semantic tree (role, name, value, state, a readable path, logical bounds, visibility), a JSON query language with built-in checks (counts, state, equal sizes, alignment, spacing, overlap, containment, text, names, focus order), typed batches with bounded `for_each` and `repeat`, waiting, logs and frame statistics, and screenshots re-rendered from the display list on the CPU backend, byte for byte the goldens' pixels. `Harness` is a drive target too, so a request runs in a test. An app can register named, typed actions (`DriveActions`, `ShellOptions::drive`): a query reads the app through `&A`, a command becomes one of the app's own messages through `update`, and parameters are checked against a hand-written schema first. `lintel-mcp` (`docs/drive-mcp.md`) is the stdio MCP server that launches an app headless or on a private Xvfb display with the display variables removed, or attaches to one the owner started, and maps seventeen tools onto the protocol. `LINTEL_HEADLESS=1` runs any app with no display connection (virtual windows, a real clock and tasks, an in-memory clipboard, no popups).

### The gallery

Eleven pages (window chrome, form controls, menus, lists and navigation, progress and log, toasts, dialogs and file picker, the ribbon, the Canvas page (its image viewer built) and the empty Inputs and Layout pages that Platen's widgets fill) show every widget in its states. The View menu switches the theme (`afterglow`, `afterglow-dark`, `afterglow-light`, `afterglow-classic`), the language (`en-CA`, `en-XA`, `ar-XB`, `ar`), the scale (system, 100%, 150%, 200%; X11) and the renderer (`auto`, `cpu`, `gpu`) by starting the gallery again with the new setting, since the shell owns those for a running window (UIK-188). The command line takes the same switches. See [docs/gallery.md](docs/gallery.md).

### Platen's additions

The contracts are in [docs/platen-gaps.md](docs/platen-gaps.md) (UIK-261 to UIK-273, UIK-290 to UIK-295); each package rewrites its own bullet when it lands, and one that has not says "Not built yet".

- **Core input** (WP-UIK-18, built): `EventCx::click_count` counts presses of one button on one widget within 500 ms and 6 logical pixels of the last (on the runtime's clock, so `Harness::advance` drives it) and is valid during `PointerDown`, `PointerUp` and `Click`, 0 otherwise. `EventCx::pointer` is the pointer's window position, `None` once it has left, and is set for a wheel event too. `Widget::cursor(&CursorCx, Point) -> Option<CursorShape>` (default `None`) is asked after every event, rebuild and frame: the widget holding a press first, else the innermost widget under the pointer and then its ancestors, the first answer winning, else `Default`; disabled widgets are skipped. `Runtime::cursor` returns the result, `Host::cursor` hands it to the shell, and `lintel-shell` maps it to winit's `CursorIcon` and calls `set_cursor` only when it changes, with the window's resize edges still winning; the headless runner records it. `Bounds::min_content` is set when layout asks a leaf for its least width, and `Label::wrap(true)` answers it with its longest unbreakable run and wraps at the width layout then gives it, so a wrapping label beside another widget or inside a narrow window shrinks instead of pushing its neighbours out; without `wrap` nothing measures differently. The desktop's own double-click time is not read (the constants `DOUBLE_CLICK` and `DOUBLE_CLICK_SLOP` in `lintel_core::event` are the default), and press-and-hold is not built. See [docs/platen-gaps.md](docs/platen-gaps.md) section 1 and UIK-263, UIK-264, UIK-274.
- **Marquee model** (WP-UIK-19): `lintel_widgets::marquee`, pure geometry in the app's content units with no painting. `MarqueeRect` (centre, size, angle in degrees clockwise) has `corners`, `bounds`, `contains` and `to_local`; `Marquee` and `MarqueeRules` say how one is drawn and constrained; `hit` finds the nearest handle of the active marquee, then a tick box, then the topmost body (the active one counting as topmost); `Drag` (`begin`, `create`, `update`, `commit`) moves the selection as a group, resizes in the rectangle's own frame (Shift keeps proportions, Alt resizes from the centre, a resize stops at the bounds instead of sliding) and rotates (Shift snaps to `rotate_snap`; 0°, 90°, 180° and 270° always catch within 2°); `nudge`, `constrain`, `handle_position`, `tick_position` and `handle_direction` serve the viewer. The module is registered along with the stubs for the other planned widgets, and the gallery has empty Canvas, Inputs and Layout pages.
- **Image viewer** (WP-UIK-20, built): `lintel_widgets::image_view::ImageView`, a picture in a viewport with zoom and pan and a layer of marquees over it, controlled by the app (UIK-266, UIK-296). The app owns the `View` (`Zoom::{Fit, Fill, Scale}` with `Scale` in logical pixels per picture pixel, and a centre in content units) and reports through `on_view`; `View::{step, step_by, fit_rect, panned, resolve}` and `Transform` do the maths (one step is ×1.25 about an anchor that stays put; `Fit` leaves an 8 px margin; the pan never lets the picture leave the viewport). The picture is drawn into its `place` through `image_with` (nearest above 400%, `nearest_above`), clipped to `rows_ready` with an optional 2 px accent scan line, on `surface.glass` with a hairline over `surface.app` (dark) or `surface.panel` (light). `RegionOverlay { image, place, clip, opacity }` layers draw in the order given over the picture and under the marquees, each clipped to its marquee's current outline (even mid-drag) and in a layer only below opacity 1.0, each prepared from its own image so replacing one leaves the rest cached (UIK-290). `dim_outside(Some(0.35))` fills black over the content and draws the surround, glass, picture and overlays again under each marquee's outline. Marquees draw dashed when inactive (accent when selected), solid accent with eight 10 px handles and a rotate handle when active, and a chip at the top start corner holding the tick, the text and the turn arrow. Pointer: handles resize (along a turned rectangle's sides) or rotate, a body activates and moves the selection, Ctrl or Shift click changes the selection, empty content draws or pans (`EmptyDrag`), a middle drag or Space with a drag pans, a secondary click goes to `on_context`, a double-click sends `Open`, Ctrl+wheel zooms about the pointer (1.25 a notch), the wheel pans, and scroll indicators drag; a drag is drawn from the widget's own state, sends `Changing`, then one `Changed` or `Create` on release, and Escape sends `Cancelled` (Escape is taken only during a drag). Cursors: the resize cursor nearest `handle_direction`, `Grab` over the rotate handle or with Space held or on empty content that pans, `Move` over a body, `Crosshair` where a drag draws, `Grabbing` while panning or turning. Keyboard, one Tab stop: arrows move the selection by the small, large (Shift) or fine (Ctrl) step, Alt with arrows resizes, arrows pan with none active, Tab and Shift+Tab walk the marquees then leave, Delete and Backspace send `Remove`, Enter sends `Open`, Home and End activate the first and last, and a Space tap sends `Toggle`. Accessibility: a focusable `Group` named by the label holding an `Image` (when `picture_label` is given) and a `ListBox` named "Selections" with a `ListBoxOption` for each marquee (name, description, place in the set, selected, toggled), the active one as the active descendant. Chrome mirrors in a right-to-left locale (the chip and tick, the vertical scroll indicator); the picture and its coordinates do not. Budgets in `make image-view-budget` (UIK-304). The Canvas page shows it. See [docs/platen-gaps.md](docs/platen-gaps.md) section 3 and UIK-296 to UIK-304.
- **Live images** (WP-UIK-21; decisions UIK-268, UIK-291, UIK-305 to UIK-309): `lintel_scene::image::LiveImage` is a picture the app changes a band of rows at a time: a never-reused `id`, a `generation` each write bumps, `write_rows` and `write_rect` (straight RGBA8, premultiplied on the way in; rows past the edge cut off, a wrong byte count ignored), `resize` (same id, every row changed) and `image()`, a snapshot `Image` whose `live()` is a `LiveTag` of the id, the generation and the row bands of the last 32 generations (`changed_since`). Pixels are copy on write with one spare buffer, so a steady stream of writes swaps between two buffers and allocates nothing (`resize` reuses a buffer of the same byte count only). `Image::downscaled_rows` averages a band of output rows with the code `downscaled` runs. Both backends key a live image by its id (and its drawn size when smaller than itself) and update that one entry in place: the CPU backend prepares only the output rows the changed bands reach, byte for byte a full prepare; the GPU backend uploads the whole image on a new generation (vello 0.12 has no partial upload). Plain images keep their address key; entries not drawn in the last 120 renders are dropped before the 256-entry limit clears the cache. `make live-image-budget`.
- **Icon buttons and the toolbar** (WP-UIK-22, built; decisions UIK-330 to UIK-339): `Button::icon` (a 16 px glyph before the label, 28 px tall), `icon_only` (28 px square, the label is its name) and `toggled(Some(on))` (raised while on, `toggled` in the tree); `Button::on_hold(start, end)` for the pointer and Space (repeats ignored, ends on release, leaving or focus loss) and `Shortcuts::bind_hold` for a held key (ends on release whatever the modifiers); `segmented_icons`; `toolbar(label, groups)`, one Tab stop (`Widget::roving_focus`, `EventCx::stops` in core) with Left and Right (swapped in right to left), Home and End among enabled controls, and a `Toolbar` node; fifteen new `RibbonIcon` glyphs (`ZoomIn`, `ZoomOut`, `ZoomFit`, `ZoomSelection`, `RotateLeft`, `RotateRight`, `Add`, `Duplicate`, `Remove`, `Detect`, `Refresh`, `Portrait`, `Landscape`, `Reset`, `Tick`), none mirrored; `button::paint_glyph`. The Canvas page's toolbar section shows a tool strip and a held Before button.
- **Number field** (WP-UIK-23, built; decisions UIK-310 to UIK-319): `TextField::hint` and `error` draw a note under the box (muted, or in the error tone with the red border), read as the field's description; `suffix` draws a unit inside its end; `draft(true)` keeps the typed text in the widget until Enter, blur or Escape drops or commits it, or the app's value changes; `on_commit(String)` fires on Enter and on blur after an edit; `spin(SpinValue)` makes the node a `SpinButton` with its number, range and step. `lintel_widgets::number_field::NumberField` is a draft text field that commits numbers: `range`, `step`, `big_step`, `decimals`, `snap`, `unit`, `hint`, `error`, `steppers` and `on_commit(f64)`. Up and Down step, Shift and Page Up and Page Down take the big step (ten steps unless set), Home and End go to the range's ends when it has them, Enter commits, Escape drops the draft, and the wheel steps only while the field is focused. A commit parses (ASCII digits, `.` or `,`; `number_field::parse`), clamps, snaps if asked, rounds to the decimals and sends the number; text that does not parse goes back to the app's number and sends nothing. Two 16 px steppers sit at the end of the box (the start in right to left), named "Increase {label}" and "Decrease {label}" from the catalogue, and are not Tab stops. `SetValue` from assistive technology commits. The Inputs page's number field section shows a resolution, a width with a hint, a height with an error and a disabled depth. `make number-field-budget` holds a key to the frame description under 1 ms.
- **Section and split pane** (WP-UIK-24, built; decisions UIK-321 to UIK-329): `lintel_widgets::section::section(title, open, on_toggle, body)` is controlled by the app, with `trailing`, `leading`, `summary` (one muted line under the title while closed) and `description` (read after the title, never drawn). The heading row is at least 32 px: a 12 px chevron at the start (end-pointing closed, down open, mirrored in right to left), the leading element, the title in the bright text colour (it wraps) and the summary. A click anywhere on the heading, Enter and Space toggle it; the trailing element is its own Tab stop after the heading and its clicks do not toggle; the body appears and goes at once. Accessibility: the heading is a `Button` named by the title with `expanded`, the body a `Group` named by the title (`controls` is not set, UIK-322). `lintel_widgets::split::split(label, first, second, position, on_resize)` puts the first pane `position` px wide at the start side and gives the rest to the second, with `limits(min_first, max_first, min_second)`, `default_position`, `collapsed`, `on_collapse` and `step`. The divider is a 1 px `border.subtle` line in a 6 px gutter with the column-resize cursor; a drag sends the clamped width on each move, a double click sends the default, and it is a Tab stop: Left and Right move it by the step (16 px, 64 with Shift; swapped in right to left), Home and End go to the limits, Enter asks the app to collapse or restore the first pane. It is a `Splitter` named by the label with the width as its value between the limits. The Layout page shows a column of three sections (one with a trailing switch) beside a placeholder pane, with a wrapping hint. `make section-split-budget` holds a divider drag frame under 8 ms (p95). See [docs/platen-gaps.md](docs/platen-gaps.md) section 6.
- **Slider** (WP-UIK-25): `Slider` (with a reference marker and an inline label) and `slider_with_field`. Not built yet.
- **Two-axis scrolling** (WP-UIK-26): `ScrollAxis` and `scroll_view_axis`. Not built yet.
- **App catalogue and text adapter** (WP-UIK-27): `lintel_i18n::build::compile_app`, `register`, `check::check_app`, and `lintel_text::shell::ShellText`. Not built yet.
- **Tile grid** (WP-UIK-28): `TileGrid` in a wrapping grid or a strip. Not built yet.
- **Held input and frame stamps** (WP-UIK-29): releases for held keys and the pressed pointer when the window loses the focus, `App::frame_stamp` recorded with each frame, and `wait_for` `stamp_at_least`. Not built yet.

## Interfaces

- `Backend` (in `lintel-render`): `kind`, `describe` and `render(&DisplayList, Target)`.
- `Platform` (in `lintel-shell`): `kind` and `appearance`, with `Appearance { scheme, reduced_motion, text_scale }`.
- `WindowHooks` (in `lintel-shell::app`): what differs by operating system for the shared event loop (session, extra window attributes, presenter, clipboard, the system's appearance and a watcher for its changes). `LinuxPlatform` implements it; so does the Windows half.
- `Presenter` (in `lintel-shell::window`): puts a display list on a window; the renderer package supplies the real one.
- `Host` (in `lintel-shell::child`): what a window shows; implemented for core's `Runtime`.
- `App::width_changed` (in `lintel-core`): the window's logical width changed; return true when the view fits itself to it (the ribbon does), so the view is rebuilt.
- `EventCx::click_count` and `pointer`, `Widget::cursor`, `lintel_core::cursor::{CursorShape, CursorCx}`, `Runtime::cursor`, `Host::cursor` (in `lintel-shell::child`), `Bounds::min_content` and `Label::wrap` (core input); `Harness::{cursor, double_click, drag, press_button}` (in `lintel-test`).
- `PaintCx::image`, `image_with`, `fill_brush` and `fill_linear_gradient`, `Image::from_rgba8`, `ImageFilter` and `lintel_widgets::picture::Picture` (pictures and gradients); `WindowConfig::icon`, `WindowIcon` and `ChildSpec::icon` (window icon); `Element::region`, `lintel_core::region::{Region, Landmark}` and `Command::FocusRegion` (focus regions).
- `lintel_widgets::image_view::{ImageView, View, Zoom, ViewGeometry, Transform, RegionOverlay, EmptyDrag, MarqueeEvent}` (the image viewer); `make image-view-budget`.
- `WindowControls` and `TextMeasure` (in `lintel-core`): the traits the title bar and layout use.
- `cargo xtask check-i18n`, `check-tokens` and `size` (`size --report` prints the sizes and passes): the repository's checks.
- `DriveTarget`, `Driver` and the `lintel-drive/1` protocol (in `lintel-drive`), `DriveActions`, `ActionRegistry`, `Schema` and the `actions` and `call` methods (in `lintel-drive`), `Harness::drive` and `Harness::with_actions` (in `lintel-test`), `ShellOptions::drive` and `Host::as_any_mut` (in `lintel-shell`, feature `drive`), `Runtime::is_settled` and `pending_len`, and `Host::is_settled`, `pending_len`, `wants_frame`, `focus_order`, `focused_node`, `rtl`, `set_theme` and `set_reduced_motion` (in `lintel-shell::child`).
- `lintel-gallery [--page NAME] [--theme ID] [--locale TAG] [--scale PERCENT] [--renderer NAME] [--version] [--help]`.
- `LINTEL_RENDERER`, `LINTEL_UPDATE_GOLDEN`, `LINTEL_CLIPBOARD`, `LINTEL_SHELL_LOG`, `LINTEL_SHELL_SIMULATE_DEVICE_LOSS`, `WINIT_X11_SCALE_FACTOR` (the gallery's scale switch), `LINTEL_DRIVE`, `LINTEL_HEADLESS`, `LINTEL_HEADLESS_SCALE` and `LINTEL_DRIVE_SHOTS_ROOT`, `LINTEL_MCP_ROOTS` and `LINTEL_MCP_OUT` (the folders `lintel-mcp` may launch from and write into): environment variables.

## Settings and defaults

| Setting | Default | Meaning |
| --- | --- | --- |
| Theme | `afterglow`, following the system's light or dark setting to `afterglow-light` | Other themes: `afterglow-dark`, `afterglow-classic`. An app changes it at run time with `Command::SetTheme` (UIK-255) |
| Base font size | 13 px | Inter body, Space Grotesk headings, JetBrains Mono code |
| Renderer | `auto` | `LINTEL_RENDERER` or `--renderer` |
| Window controls style | `gnome` on Linux (or the desktop's own layout), `win11` on Windows | |
| Window radius | 12 px on Linux, the OS's rounding on Windows 11 | `window-radius` role |
| Locale | the system's, falling back to en-CA | |

## Security and privacy

Lintel reads the system's appearance settings and the clipboard on request, opens native file dialogs and talks to no network. It collects nothing. The drive interface is a remote control for the app, so it is compiled out by default, off at run time unless `LINTEL_DRIVE=1`, local only (a private Unix socket, or loopback on Windows, never another address), guarded by a per-session token, and has no way to run code.

## Limits

| Budget | Value |
| --- | --- |
| Gallery release binary, GPU and CPU | Spike measurement plus 25%, ceiling 24 MB |
| Gallery release binary, CPU only | Ceiling 13 MB (12 before UIK-230) |
| Cold start to first frame | 250 ms on CPU, 300 ms on GPU |
| Full redraw at 1280 × 800, CPU | p95 8 ms at 1x, 16 ms at 2x |
| Full redraw at 1280 × 800, GPU | p95 4 ms at 1x, 8 ms at 2x |
| Idle | No redraws when nothing animates; RSS 100 MB or less |
| CI wall time | 10 minutes |
| Platforms | Linux (Wayland and X11); Windows 10 1809 and Windows 11 |

Raising a budget is a recorded decision with the measured cost.

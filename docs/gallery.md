# Gallery

`apps/gallery` is the demo app, the source of the gallery goldens and the app the evidence screenshots are taken from. It is an ordinary core app (`Gallery`, in the `lintel-gallery` library) run by the real shell, so what a screenshot shows is what the shell draws.

## Pages

The sidebar lists eleven pages. Each shows its widgets in their states: at rest, disabled and invalid, with the first of each kind live (it changes the model) so a person can click and type.

| Page | Shows |
| --- | --- |
| Window chrome | The title bar in the GNOME, KDE Plasma, Cinnamon, Windows 11, Windows 10 and macOS controls styles (drawn disabled, so a click never acts on the gallery's own window), and the status bar |
| Form controls | Buttons in four variants, text fields (rest, filled, invalid, disabled), checkboxes (off, on, mixed, invalid, disabled), switches, radios, dropdowns, badges and a card |
| Menus | The window's own menu bar (File, View, Help), the app menu's flat list, and a context menu with a tick, a separator, shortcut text and a disabled item |
| Lists and navigation | A 10,000-row virtual list with a filter, a ticked list, the tree, the tab strip, the step sidebar and a scroll view |
| Progress and log | Determinate, indeterminate (on the frame clock), finished and failed bars, the phase list, and a log view that a pretend build streams into from a thread |
| Toasts | A button for each tone; toasts float over the window, go by themselves (errors stay) and are announced |
| Dialogs and file picker | Buttons that open the four message dialogs as modal windows, a dialog drawn inside the page, the last answer, and the folder picker with its Browse button |
| Canvas and toolbars | The image viewer (WP-UIK-20): a test target drawn in code, three selection rectangles (one turned, one locked), the dim switch, zoom buttons and a readout of the pointer and the active rectangle; the toolbar (WP-UIK-22); and the tile grid (WP-UIK-28): a wrapping grid of five items with ticks, badges and a rotate button, and a strip of ten pages that can be reordered, turned and removed, their pictures cut from a pattern drawn in code |
| Number and slider inputs | The number field section (a resolution in dpi, a width in millimetres with a hint, a height with an error, a disabled depth); the slider section (WP-UIK-25): brightness in the one-row form with a field, centre detent, a marker and a reset button, gamma with labelled ticks, shadow detail with a long label, and quality with its label above |
| Sections, splits and scrolling | The sections and split panes section (WP-UIK-24): a settings column of three collapsible sections (one with a summary and a trailing switch) and a wrapping hint beside a placeholder pane, with a draggable divider; the scrolling section (WP-UIK-26): a strip of eight cards in a view that scrolls sideways, and the same cards on a board of three rows that scrolls both ways, each card with a button so Tab walks into the hidden part |

The Canvas, Inputs and Layout pages are the ninth to eleventh rows. Each has one section file per planned widget (`view/canvas/{toolbar,image_view,tile_grid}.rs`, `view/inputs/{number_field,slider}.rs`, `view/layout/{section_split,scroll}.rs`) that is a heading and nothing else until its package fills it in; each section holds its own `State` and `Event`, and `Gallery` forwards the matching `Msg` variant to it (UIK-270).

The Background tasks page (`--page tasks`, or `gallery.show` through the drive interface) is a twelfth page that the sidebar does not list, so the sidebar in every other golden is unchanged (UIK-426). It shows a progress bar, Start and Cancel buttons and a count of starts for a keyed blocking job (`jobs.rs`): Start while it runs replaces it, Cancel aborts it, and a stale step never reaches the page. Its goldens are `gallery/tasks`, `gallery/tasks-running` and `gallery/tasks-cancelled`.

The Ribbon page is the eighth row: the ribbon in its full, compact, simplified and collapsed forms and the classic toolbar, as disabled samples. The live ribbon is under the menu bar on every page.

The window's own title bar, menu bar, page list and status bar are the chrome, menus, lists and status widgets in use. Every visible string is in `messages/en-CA.toml` under `gallery.*` (or the widgets' own sample strings); `cargo xtask check-i18n` keeps it so.

## The four switchers

The View menu holds a submenu for each switch, with the current choice ticked. The status bar says what is in force.

| Switch | Choices | How it reaches the window |
| --- | --- | --- |
| Theme | afterglow, afterglow-dark, afterglow-charcoal, afterglow-light, afterglow-classic | `Theme::load` before the window opens |
| Language | en-CA, en-XA (accented and 30% longer), ar-XB (right to left), ar | `lintel_i18n::set_locale` before the window opens; the reading direction is read then |
| Scale | system, 100%, 150%, 200% | `WINIT_X11_SCALE_FACTOR` (X11 only; on Windows the system sets it and the items are disabled) |
| Renderer | automatic, CPU, GPU | `LINTEL_RENDERER` (see "What the renderer switch does") |

The shell owns a window's theme, scale and renderer, and a locale's direction is read when the window opens, so none of them can change under a running window. A switcher therefore starts the gallery again with the new setting (`Settings::args`), on the same page, and closes the old window. The command line takes the same switches, which is how the evidence is made:

```sh
lintel-gallery --page forms --theme afterglow-light --locale ar-XB --scale 200 --renderer cpu
```

`--version` and `--help` print and exit. A run that asks for a scale or a renderer the environment does not hold yet starts itself again with the variable set, because the shell reads both before the window exists.

**A change the gallery would like from the shell and core** (the shell's owner decides; UIK-188): an app-level command to change the theme (`Runtime::set_theme` exists but the app cannot reach it), a locale change that also sets the direction (`Runtime::set_direction`), and a scale override. With those the switchers would change the open window and the gallery would not need to start itself again.

### What the renderer switch does

`gpu` and `auto` pick the GPU backend where there is a real adapter, and the shell logs it (`LINTEL_SHELL_LOG=1`), but the shell does not present GPU frames yet (`render.rs` draws any choice on the CPU backend until `attach_window` is wired). So the switch is wired and honest, and a window on the GPU is not shown. GPU output is checked headless instead: every gallery golden is drawn again on the GPU backend and held to the CPU frame by the parity metric (`make parity`).

## Goldens

`apps/gallery/tests/pages.rs` drives the gallery in the harness and checks `tests/golden/gallery/`:

- Every page at 1x and 2x, with its accessibility tree, in the default theme and en-CA. The window is as tall as the page, so the golden holds all of it.
- Every page at 1x in en-XA and in ar-XB.
- Chrome, forms, lists, progress and canvas at 1x in afterglow-dark, afterglow-charcoal, afterglow-light and afterglow-classic, and forms and canvas with Charcoal's ground overridden to `#2b2b2b`.
- The window as the binary opens it (880 by 600, so it scrolls) at 1x and 2x, the View menu on its Theme submenu at 1x and 2x, the Language submenu, the open toasts, the context menu, and a changed state of the forms, lists, progress and dialogs pages.

`make goldens` runs them on the host and then inside the pinned Rust image (`scripts/goldens-docker.sh`), byte for byte. `make parity` draws each of them again on the GPU backend (lavapipe in CI) and compares. `LINTEL_UPDATE_GOLDEN=1` rewrites them; make them inside Docker (`scripts/goldens-docker.sh --update`) so the bytes are the CI image's.

## On the real shell

`scripts/shell-linux/gallery.sh` runs the binary in a private headless mutter with real pointer and key input: every page, the themes, locales, scales and renderers, the sidebar, a live checkbox, the toasts (and that the timed ones go), the dialogs (a second window opens, the parent ignores a click, Escape closes it, the page shows the answer), the View menu, a theme switch and a language switch (one window remains, in the new setting), the context menu and the pretend build. It prints PASS or FAIL for each check. `make gallery-linux GALLERY_SHOTS=<folder>` builds and runs it and keeps the screenshots.

**Windows.** The goldens are made with one platform's chrome (`Gallery::on_platform(ControlsStyle::Gnome, true)`), so the same test binary built for Windows draws the same bytes: the gallery's 19 page tests, cross-built with `cargo xwin test --target x86_64-pc-windows-msvc -p lintel-gallery --no-run` and run under Wine, pass against the Linux goldens byte for byte. The binary itself uses Windows 11 controls on Windows. A run in the Windows 11 VM goes through `scripts/windows/` (`vm.sh`, `launch.ps1`) with the EXE built on the host by `cargo-xwin` and nothing else copied in; it was not made for this package because another agent had the VM running (see the evidence folder's README).

## The pictures example

`cargo run -p lintel-gallery --example pictures` opens a small window that shows what an app with its own artwork needs (UIK-231 to UIK-236): a `Picture` smooth and nearest, a three-stop gradient from `PaintCx::fill_linear_gradient`, a window icon from RGBA pixels (`xprop -id <window> _NET_WM_ICON` shows it on X11) and three focus regions (sidebar, content, status bar) that F6 and Shift+F6 walk, with a button that jumps to the status bar by name. Its goldens are the widget tests `crates/lintel-test/tests/picture.rs` and `regions.rs` and the renderer's `scene/pictures`, not a gallery page, so no existing gallery golden changed.

## Known gaps

- `ShellText` (`apps/gallery/src/text.rs`) is a copy of the harness's `SharedText`, the one adapter that gives the shell real shaped text (`lintel-text`'s own `Measurer` does not draw glyphs). The harness crate carries the GPU backend and the PNG encoder, which the CPU-only binary must not, so the gallery cannot depend on it; a runtime adapter in `lintel-text` retires both copies (UIK-186).
- Long text is given a width (`TEXT_WIDTH`), because the layout engine measures a label with no width of its own on one line, and one line wider than the window widens everything above it, the title bar's buttons included. Wrapping at the window's width is core's to do (UIK-189).
- The dropdown's open list floats over the page (UIK-242), so the Forms page shows the dropdown closed and the open one is in `tests/golden/widgets/dropdown-*`.

## Scrolling, the title and the window menu (UIK-205 to UIK-209)

Every page scrolls in the window the binary opens (880 by 600): the wheel, Page Up and Down, Home, End and the arrows (before anything has the focus too), and the scrollbar, by dragging its thumb or pressing the track. Touch is not there yet (core has no touch events). The title bar names the view; the window manager's title is "<view> — Lintel gallery". The app menu is a flat list: the Lintel icon and name, then Window (Show menu bar, Show title bar, Window control style, Commands row, Underlined letters), Appearance (Theme, Language), Display (Scale, Renderer), then About and Quit. A right click on the title bar (or the merged menu bar row), or Alt+Space, opens the window menu; so does a button on the Menus page.

## The app menu, the title bar and the ribbon (UIK-196 to UIK-201)

The app menu button sits where each window control style puts it (the start of the title bar; the end in KDE; none in macOS, whose bold app-name menu is the first in the bar). Its list (as UIK-207 reshaped it, above) leads with **Show menu bar** (Ctrl+Shift+M) and **Show title bar** (Ctrl+Shift+T), then Theme, Language, Scale, Renderer, **Window control style** (this system's own, GNOME, KDE Plasma, Cinnamon, Windows 11, Windows 10, macOS: any style on any system), **Commands row** (Ribbon, Classic toolbar, Hidden), **Underlined letters** (when Alt is pressed, or always), About and Quit. Window control style, underlined letters, Commands row and the two toggles change in place; the first four switchers still start the gallery again.

With the title bar hidden, the menu bar's row carries the window buttons and the app menu button and drags the window; one of the two rows always shows.

What is saved: `$XDG_CONFIG_HOME/lintel-gallery/settings.toml` (else `~/.config/lintel-gallery/`, `%APPDATA%` on Windows) holds `menu_bar`, `title_bar`, `commands`, `mnemonics` and `controls`. A flag wins over the file and the file over the defaults:

```sh
lintel-gallery --controls macos --title-bar off --menu-bar on --commands classic --mnemonics always
```

## The ribbon, tooltips, the File menu, the wordmark and the About window (UIK-220 to UIK-229)

The live ribbon under the menu bar is Folio's in look (pill tabs, a 24 px File button, a segmented Easy and Expert switch) and fits itself to the window: narrow the window and small buttons lose their labels (hover one for its name), then groups fold into one button, then move under More. Hover any ribbon button for its tooltip; Menu bar and Title bar show their shortcuts, and Reset form (on the Form tools tab) says why it is off until the form has a name. The File button drops the File menu from its own corner; the chevron at the row's end folds the ribbon to its tabs, and a tab click then floats the panel over the page with a Pin button. The Ribbon page's samples are disabled copies: the collapsed one draws its panel in the layout, and a last sample is fitted to 330 px.

The app menu's header is the Lintel lockup (`assets/wordmark.svg`); the name is still its accessible name. About (the menu entry, the ribbon button and the Dialogs page's About button) opens the About window: art that sways and turns when dragged, the version chip (a click copies "Lintel 0.0.0 (debug) · linux x86_64 · Automatic" and the chip says "Copied" for a moment), the About, Credits and Licence panes, and links that open in the desktop's browser.

## The toolbar section (UIK-330 to UIK-339)

The Canvas page's first section is a tool strip shaped like Platen's: a view switch, Detect, the Add toggle, Duplicate, Remove, the rotate pair and the zoom group, each icon button with a tooltip (Remove says why it is off when no selection is left), then a second toolbar with a labelled Detect button, an icon switch for the page's orientation and a Before button that is held. Tab reaches each toolbar once and the arrow keys, Home and End move along it. Under them a status line counts the selections and the turn, and another says whether Before is held. Under those, a narrow column (168 px) shows the review fixes (UIK-390 to UIK-394): a switch that fills the column and shares it equally, one that is only as wide as its options, a preset dropdown whose long name is cut to one line with an ellipsis (it stays 28 px tall), and an enabled Detect button beside a disabled one (a subtle border and 40% text).

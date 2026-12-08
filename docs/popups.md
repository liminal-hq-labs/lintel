# Popups

Menus can leave the window. Where the shell has popup surfaces, each open menu panel is a surface of its own that the compositor or the system places, so a context menu near the window's edge reaches over the desktop instead of being clipped by the frame. Where it has none, and in every golden, the menu is drawn inside the window as it always was. Decisions UIK-210 to UIK-217.

## The seam

- **Core** (`lintel-core/src/popup.rs`). A `PopupSpec` says what a floating thing wants: the anchor rectangle in window coordinates (a menu bar title, a submenu's row, a point as a one-pixel rectangle), the `Hook` on it the popup attaches to, the `Hook` that is the way it grows, `Adjust` (slide and flip on each axis), its content size, its corner radius and its parent popup. A `PopupFrame` is a spec and the popup's own display list, still in window coordinates, so nothing is translated and a flip changes nothing in what is drawn. `PopupSpec::preferred` and `resolve` are the pure placement and flip and slide rules, for a shell with no positioner of its own.
- **Widgets** (`lintel-widgets/src/popup_seam.rs`, `menu_popup.rs`). A widget asks its context (`PopupAware::wants_popups`, `PaintCx::popups_supported`) and paints with `PaintCx::popup(spec, content, paint)` or the old way. The menu layer lays out unclamped, reads back `Placements` (where each popup landed) and takes its hits from them. Escape, the keyboard rules, shortcuts and the click-outside rule did not change.
- **Shell** (`lintel-shell/src/popup.rs`). `Popups` keeps the surfaces equal to the frames the app asks for: a new popup opens, a gone one closes, one whose anchor or size changed is made again, and every frame is drawn into its surface. A submenu opens only once the runtime has seen where its parent landed. `PopupComposer` draws the content with a small menu shadow in a transparent margin. `PopupHost` is the platform's half.
- **Events back.** `Event::PopupPlaced` (where the surface really is), `PopupPointer` (window coordinates, possibly outside the window), `PopupClosed` (the compositor dismissed it), `PopupRetired` (the shell took it down) and `WindowDisturbed` (the window moved, was resized or lost the focus).

`LINTEL_POPUPS=off` turns popups off in a running shell, for comparison.

## Wayland

`linux/wayland_popup.rs`. One `wl_surface` with an `xdg_popup` role per panel on the window's own connection, so the window's `xdg_surface` is the parent (the vendored winit gives it out, `third_party/winit/PROVENANCE.md`). An `xdg_positioner` carries the anchor, gravity and adjustment, so the compositor flips and slides against a screen the client cannot see and answers with `configure(x, y)`. A grab on the seat dismisses the popup on a click outside the app (`popup_done`); its serial is the last button press or key, which the module reads from a pointer and keyboard of its own. A 12 px transparent margin holds the shadow, with `set_window_geometry` on the content and a `wp_viewport` so a buffer at 1.25 is shown whole. Both presenters send an ARGB `wl_shm` buffer: the CPU one rasterises with vello_cpu, the GPU one with vello on the GPU and reads the frame back (backends are pooled, because starting vello takes about 85 ms in a debug build). Presenting a wgpu swap chain over the popup's `wl_surface` was tried and made mutter 51 crash after a few menus, so a popup is never a swap chain on Wayland. A closing popup is unmapped and the compositor waited for before its objects are destroyed.

Keys: a grab moves the keyboard focus to the popup. The winit patch registers the popup surface as the window's own, so the focus move is not a focus change and keys typed over a menu reach the same code as before.

## X11, Windows and macOS

- **X11 and Xwayland** (`winit_popup.rs`; the GPU presenter there is a swap chain over the popup window, run in mutter's Xwayland for a menu, with no crash): an override-redirect `POPUP_MENU` window, placed by the shell, never focused, so the keyboard stays with the window. No pointer grab: a click on another application shows as the window losing the focus, which closes the menu; a click on a bare desktop does not.
- **Windows** (`winit_popup.rs`, `platform_window`): a `WS_POPUP` winit window with `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`. **Never run on Windows**; compiles for `x86_64-pc-windows-msvc` and `-gnu`. No layered per-pixel alpha, so no shadow.
- **macOS:** `popup_host` answers `None` (not supported), so menus are drawn. See [macos.md](macos.md).

## Dismissal

| What | Where it is handled |
| --- | --- |
| Escape, and a click on the page outside the menu | The menu layer, as before |
| A click outside the app | Wayland: the compositor's `popup_done`. X11 and Windows: the window losing the focus |
| The window moves, is resized, loses the focus | `WindowDisturbed`, which tells each owner `WidgetEvent::PopupClosed` |
| Another popup opening | The same key is retired and made again |

## Tests

- `crates/lintel-core` and `crates/lintel-shell`: the placement, flip and slide rules, and the surface diffing against a fake host.
- `crates/lintel-test/tests/popups.rs`: the drawn path asks for nothing and the goldens are unchanged; with popups on, one popup per panel, chained submenus, the compositor's answer moving the panel and its hits, and each kind of dismissal.
- `scripts/shell-linux/popups.sh GALLERY SHOTS`: headless mutter, real input, on the GPU and CPU presenters at the monitor's scale 1 and 1.25 (`scale.py`): a context menu at the window's corner reaches beyond the frame (rectangle and pixels), Escape, a click inside and a click outside the app close it, keys reach the menu, the View menu's submenu is a second popup, and at the screen's edge the compositor moves it.

## Not done

- Dropdown lists and tooltips draw inside the window still, on core's overlay layer (the dropdown's list since UIK-242); the seam is ready for them (UIK-215), and `Overlay::surface` to put an overlay on it is not built (UIK-240).
- A real X11 pointer grab, per-pixel alpha on Windows, and everything on macOS.
- Nothing here ran on the owner's GNOME session, on KDE or wlroots, on Windows or on a Mac; see `OWNER-CHECK.md` in the evidence folder.

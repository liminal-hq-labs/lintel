# winit 0.30.13, patched

This is winit 0.30.13 from crates.io (Apache-2.0, see `LICENSE`) with `src/`, `build.rs` and the manifest only (no examples, tests or docs), plus two patches, `lintel-shadow-margin.patch` and `lintel-popups.patch`, which are already applied to `src/` (the second on top of the first). The workspace uses it through `[patch.crates-io]` in the root `Cargo.toml`.

## What the patch adds (UIK-202)

Wayland only. winit 0.30 gives no way to set `xdg_surface.set_window_geometry`, which a window drawing its own shadow in a transparent margin needs so that the compositor's snapping, tiling and sizes leave the shadow out, and it does not see the tiled edges mutter reports.

- `WindowExtWayland::set_shadow_margin(u32)`: the margin in logical pixels on each side. The window geometry becomes the surface less the margin, compositor sizes (which are geometry sizes) get it added, and the minimum and maximum sizes sent to the compositor have it taken off.
- `WindowExtWayland::shadow_margin()`: the margin in effect, which is zero while the window is maximised, fullscreen or tiled.
- `WindowExtWayland::is_tiled()`: whether any tiled edge is set. winit's own `is_stateless` is also made to count the per-edge tiled states (xdg-shell version 2), which mutter sends instead of the single old `tiled` flag.
- The margin applies when the client-side frame is hidden or absent, which is the case on GNOME for an undecorated window.

## What the second patch adds (UIK-212)

Wayland only, for popups the client makes itself with `xdg_popup` (`crates/lintel-shell/src/linux/wayland_popup.rs`).

- `WindowExtWayland::xdg_surface()`: the window's `xdg_surface`, which an `xdg_popup` names as its parent.
- `WindowExtWayland::add_popup_surface(surface)` and `remove_popup_surface(surface)`: declare a `wl_surface` the client made to be a popup of the window. The keyboard handler then treats `wl_keyboard.enter` on it as the window's own focus (keys typed over it are the window's keys, with no `Focused` event), ignores `leave` from it, and ignores the window's own `leave` while it has a popup. Without it a grab moves the keyboard focus to the popup and the window sees a focus loss.
- Known gap: when the grab ends because the user clicked another application, the window's `leave` was ignored, so winit still thinks the window has the focus until the next focus event.

The diff is `lintel-popups.patch` (`patch -p1` in the folder that holds `src/`, after the first).

## To refresh

Apply `lintel-shadow-margin.patch` and then `lintel-popups.patch` to a fresh copy of the new version's `src/` (`patch -p1`), fix what moved, rebuild it, rerun `scripts/shell-linux/wayland.sh` and write the new diff back. To drop it: remove `third_party/winit`, the `[patch.crates-io]` entry and the `exclude` line from the root `Cargo.toml`, and use whatever the new winit exposes.

# winit 0.30.13, patched

This is winit 0.30.13 from crates.io (Apache-2.0, see `LICENSE`) with `src/`, `build.rs` and the manifest only (no examples, tests or docs), plus one patch, `lintel-shadow-margin.patch`, which is already applied to `src/`. The workspace uses it through `[patch.crates-io]` in the root `Cargo.toml`.

## What the patch adds (UIK-196)

Wayland only. winit 0.30 gives no way to set `xdg_surface.set_window_geometry`, which a window drawing its own shadow in a transparent margin needs so that the compositor's snapping, tiling and sizes leave the shadow out, and it does not see the tiled edges mutter reports.

- `WindowExtWayland::set_shadow_margin(u32)`: the margin in logical pixels on each side. The window geometry becomes the surface less the margin, compositor sizes (which are geometry sizes) get it added, and the minimum and maximum sizes sent to the compositor have it taken off.
- `WindowExtWayland::shadow_margin()`: the margin in effect, which is zero while the window is maximised, fullscreen or tiled.
- `WindowExtWayland::is_tiled()`: whether any tiled edge is set. winit's own `is_stateless` is also made to count the per-edge tiled states (xdg-shell version 2), which mutter sends instead of the single old `tiled` flag.
- The margin applies when the client-side frame is hidden or absent, which is the case on GNOME for an undecorated window.

## To refresh

Apply `lintel-shadow-margin.patch` to a fresh copy of the new version's `src/` (`patch -p1`), fix what moved, rebuild it, rerun `scripts/shell-linux/wayland.sh` and write the new diff back. To drop it: remove `third_party/winit`, the `[patch.crates-io]` entry and the `exclude` line from the root `Cargo.toml`, and use whatever the new winit exposes.

# Window chrome

Ported from the shared chrome in Waypoint's `packages/chrome`, which Planboard, the Installer Studio, Folio and Fizz Level Studio copy.

## Model

Rust ports of `ButtonLayout` (`start` and `end` lists), `ChromeButton` (`appMenu`, `windowMenu`, `minimise`, `maximise`, `close`, `keepAbove`, `keepBelow`, `shade`, `stick`, `help`), `ControlsStyle` (`gnome`, `kde`, `cinnamon`, `win11`), `TitlebarActions` with `performedAction` (`toggleMaximise`, `minimise`, `close`, `menu`, `none`), and the `WindowControls` trait in `lintel-core`, whose methods mirror the TypeScript adapter.

## Metrics

| Part | Value |
| --- | --- |
| Title bar | 40 px, a three-column grid (`minmax(0,1fr) auto minmax(0,1fr)`) so the title is exactly centred; `titleAlign` start for the Windows style |
| Controls | 28 px with a 2 px gap; 44 px in touch mode |
| Window radius | 12 px on Linux, 0 when maximised; Windows 11 rounds its own corners |
| Linux shadow margin | 8 px; unfocused, only the 1 px ring stays |
| Unfocused | Muted title, controls at 0.55 opacity |
| Transitions | 120 ms ease-out, off under reduced motion |
| Status bar | 28 px |

## Slots

`start` (app mark and the app menu button, then the quick actions), `center` (the instance name and subtitle; empty without an instance) and `end` (app actions). The centre and the window's title are for the document or instance; the app's name is on the app menu button (UIK-400). The quick actions are a strip of icon buttons after the app menu button (UIK-402 to UIK-405). Whether the strip fits is an estimate from three constants (`QUICK_RESERVED_WIDTH`, `QUICK_SLACK_WIDTH`, `QUICK_TITLE_WIDTH`), one figure for every controls style, read through `TitleBar::quick_actions_needed` (UIK-442).

## Defaults

- **Linux:** `gnome` with `end: [minimise, maximise, close]`, overridden by the desktop's own button layout and title bar actions when the shell's reader finds them (the portal, gsettings, kwinrc and xfconf; UIK-176). The app keeps the `Appearance` from `App::appearance_changed` and gives it to `TitleBar::appearance`, so a change of layout while the window is open moves the buttons (the shell's probe example shows it, with the app menu button in the `start` slot under `Menus::host`; UIK-181).
- **Windows:** `win11`, a start-aligned title, 46 px full-height controls flush right and a close hover of `#c42b1c`. The window keeps the system shadow, OS rounding, Aero snap and Win+arrow, and offers the snap layouts flyout.
- **Window menu:** the system menu of a window (UIK-208): Restore, Move, Size, Minimise, Maximise, Always on top, Move to workspace, More options… and Close. It is the default right click on the title bar and opens with Alt+Space. What the shell cannot do yet is dimmed: Size and Move to workspace (no `WindowAction`), and More options… (the compositor's own menu) except on Windows. It is an overlay (UIK-173), flipped to stay inside the window.
- Art never shows macOS traffic lights; illustrated chrome is GNOME or Adwaita style.

## Windows mechanics (from the spike, UIK-43)

An undecorated winit window keeps the system shadow, rounding and Aero snap but has no snap flyout. The shell subclasses the window so the maximise button answers `WM_NCHITTEST` with `HTMAXBUTTON`, turns non-client mouse messages back into the client messages the shell handles, answers the resize bands with the system's edge codes and asks DWM for round corners. All of it lives in `src/windows/**`, with no `windows-sys` dependency in the spike.

## Linux mechanics (from the spike, UIK-36 and UIK-37)

The window has an 8 px transparent margin for the shadow and the resize zones. softbuffer cannot present it on Wayland, so only the GPU backend shows it. winit 0.30 does not report the tiled state, so the margin stays when tiled.

## In Lintel

- `TitleBar::new().title(..).controls_style(..).button_layout(..).titlebar_actions(..)` becomes an `Element`; `StatusBar` and `WindowMenu` are built the same way. `examples/chrome.rs` in the gallery shows all three.
- The Windows shell's `ChromeLayout` default matches the `win11` style; `TitleBar::metrics` gives the numbers for another layout. Parts of the bar that take the pointer on Windows (an app menu, say) must be listed as `interactive` areas.
- Limits: no transitions, no ellipsis, no shadow on the menu, and the app passes the window size to place the menu (UIK-129, UIK-131, UIK-132).

## Six styles (UIK-197)

`ControlsStyle` has `gnome`, `kde`, `cinnamon`, `win11`, `win10` and `macos`. Any can be shown on any system: the desktop's reader only supplies the default, and each style carries its own button layout (`ControlsStyle::default_layout`) used unless the app gives a layout or reads the desktop's. Cinnamon is the real Mint-Y look (32 by 30 px slots, an 18 px disc, an accent close at rest, thin glyphs; measured from `/usr/share/themes/Mint-Y`). Windows 10 is Windows 11's flush 46 px buttons with square glyphs, `#E81123` for the close hover and a 30 px bar. macOS is three 12 px lights at the start, grey when unfocused, with glyphs on all three while the pointer is over the group (approximate figures; see `docs/macos.md`). The sizes and colours of other platforms' own looks are named constants in `window_buttons.rs`, not theme tokens.

## Fixed-size and centred windows

`WindowConfig { resizable: false, .. }` gives a window with no maximise button in any style, no maximise from a double click or the window menu, no `HTMAXBUTTON` on Windows and no maximise box (UIK-450). `WindowConfig { centred: true, .. }` opens it in the middle of the monitor under the pointer; on Wayland the compositor places it (UIK-451).

## Window icon and app id (UIK-234)

`WindowConfig::icon` takes straight RGBA8 (`WindowIcon::new(width, height, rgba)`) and the shell sets it when the window is made: the title bar, task switcher and taskbar show it on X11 and Windows. A child window shares it, or has its own in `ChildSpec::icon`. Wayland has no call for a window icon; the compositor shows the icon of the desktop file that matches the window's `app_id`, so `WindowConfig::app_id` must equal that file's name without `.desktop` (for `hq.liminal.RemixBuilder.desktop`, `app_id: "hq.liminal.RemixBuilder"`), or the file must carry `StartupWMClass=` with the id the app uses. X11 gets the same value as the window class and instance, which is what a desktop file's `StartupWMClass` matches.

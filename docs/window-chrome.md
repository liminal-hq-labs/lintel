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

`start` (app mark and the app menu button), `center` (title and subtitle) and `end` (app actions).

## Defaults

- **Linux:** `gnome` with `end: [minimise, maximise, close]`, overridden by the desktop's own button layout and title bar actions when the shell's reader finds them (the portal, gsettings, kwinrc and xfconf; UIK-176). The app keeps the `Appearance` from `App::appearance_changed` and gives it to `TitleBar::appearance`, so a change of layout while the window is open moves the buttons (the shell's probe example shows it, with the app menu button in the `start` slot under `Menus::host`; UIK-181).
- **Windows:** `win11`, a start-aligned title, 46 px full-height controls flush right and a close hover of `#c42b1c`. The window keeps the system shadow, OS rounding, Aero snap and Win+arrow, and offers the snap layouts flyout.
- **Window menu:** Move, Always on top and "More options…" (the compositor's own menu, which winit offers only on Windows).
- Art never shows macOS traffic lights; illustrated chrome is GNOME or Adwaita style.

## Windows mechanics (from the spike, UIK-43)

An undecorated winit window keeps the system shadow, rounding and Aero snap but has no snap flyout. The shell subclasses the window so the maximise button answers `WM_NCHITTEST` with `HTMAXBUTTON`, turns non-client mouse messages back into the client messages the shell handles, answers the resize bands with the system's edge codes and asks DWM for round corners. All of it lives in `src/windows/**`, with no `windows-sys` dependency in the spike.

## Linux mechanics (from the spike, UIK-36 and UIK-37)

The window has an 8 px transparent margin for the shadow and the resize zones. softbuffer cannot present it on Wayland, so only the GPU backend shows it. winit 0.30 does not report the tiled state, so the margin stays when tiled.

## In Lintel

- `TitleBar::new().title(..).controls_style(..).button_layout(..).titlebar_actions(..)` becomes an `Element`; `StatusBar` and `WindowMenu` are built the same way. `examples/chrome.rs` in the gallery shows all three.
- The Windows shell's `ChromeLayout` default matches the `win11` style; `TitleBar::metrics` gives the numbers for another layout. Parts of the bar that take the pointer on Windows (an app menu, say) must be listed as `interactive` areas.
- Limits: no transitions, no ellipsis, no shadow on the menu, and the app passes the window size to place the menu (UIK-129, UIK-131, UIK-132).

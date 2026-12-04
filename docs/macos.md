# macOS shell

**Placeholder, unverified.** `crates/lintel-shell/src/macos/` compiles for `aarch64-apple-darwin` and has never run on a Mac. There is no macOS CI job yet. The seams are in the code so that the Linux and Windows halves grow around them; the real half comes after the Linux and Windows ones settle.

## What the placeholder does

- winit's own window with `with_decorations(false)`, as on the other systems.
- The shared `BackendPresenter`: the CPU backend through softbuffer, the GPU backend through wgpu on Metal.
- The clipboard through `arboard` (the general `NSPasteboard`).
- `Session::Other`: no shadow margin, no window geometry request. macOS draws the shadow and the rounded corners of any window itself.
- The default appearance (no scheme, no accent, no reduced-motion flag).

## What a real macOS shell needs

- **Clipboard.** `NSPasteboard` through arboard works for text; images, files and change counts need the pasteboard API directly.
- **Window shadow and corners.** The system's own shadow stays. A borderless window needs `hasShadow` kept on and the content view layer's corner radius matched to the system's, or the custom chrome must keep the system radius.
- **Traffic lights.** Either the native close, minimise and zoom buttons inset into Lintel's title bar (`titlebarAppearsTransparent`, `fullSizeContentView`), or custom chrome that draws them with the same hit areas and full-screen behaviour. The title bar already takes the button side and actions from `Appearance`; macOS puts them on the left.
- **System menu bar.** The app menu belongs in the menu bar, with the standard Application menu (About, Settings, Hide, Quit), not in the window. `lintel_widgets::menu_model` would need a native menu backend.
- **Popups.** `MacOsPlatform::popup_host` answers `None` (not supported), so menus are drawn inside the window (UIK-214). A real half makes a borderless, non-activating `NSPanel` at the pop-up menu level for each popup, placed from the anchor with `PopupSpec::resolve` against `NSScreen.visibleFrame`, with `NSEvent` local and global monitors for the click outside, and fed through the `PopupHost` trait in `lintel-shell/src/popup.rs`. Not built, and with the system menu bar (above) most menus will not be drawn by Lintel at all on a Mac.
- **Metal through wgpu.** The GPU backend should work unchanged; needs a check of the surface's alpha mode and of ProMotion pacing.
- **Text input.** Input methods through winit's IME events, dead keys, and the Command-key shortcuts (Cmd+C, Cmd+V, Cmd+Q) in place of Control.
- **Appearance.** Light and dark from `NSApplication.effectiveAppearance`, the accent colour, reduced motion, text size and increased contrast, with change notification.
- **Accessibility.** accesskit's macOS adapter through accesskit_winit.
- **CI and goldens.** A macOS job, signed and notarised builds and a golden check on Apple Silicon, once the half is real.

## Widgets and gallery

The `macos` window control style is real drawn code and works on every system; what is missing for a native macOS build is listed here.

| What | State |
| --- | --- |
| The `macos` style: three 12 px lights in 20 px slots at the start, grey when unfocused, glyphs on all three while the pointer is over the group, a 28 px bar, a 10 px radius, a bold centred title, a double click that zooms | Drawn, with goldens. The sizes and colours are approximate (the review found no Apple page that states them) and should be checked against Apple's Design Resources or a real Mac before the goldens are called final |
| The app menu as the bold first menu of an in-window bar, and no hamburger | Drawn |
| `SystemMenuBar` and `NativeMenuBar` in `lintel-widgets/src/system_chrome.rs`: hand the app's `MenuModel` to an `NSMenu` | Placeholder: compiles on macOS, answers `NotYetSupported`. The widgets keep drawing the bar |
| `TrafficLights` and `NativeTrafficLights`: use the window's own `NSWindow` buttons and line the title bar up with them | Placeholder: answers `NotYetSupported`. The toolkit's lights are always drawn |
| The green light's full screen and the Option-click zoom, the tiling menu on hover | Not built: the green light toggles maximise |
| The 52 px unified bar when the title bar carries toolbar content, and the 26 px radius of macOS 26 toolbar windows | Not built |
| Command key glyphs in menus (Ctrl shown as ⌘) and no mnemonic underlines in the macOS style | Not built (the review's owner decision 6) |
| The window shadow of the style, large and soft and heavier than GNOME's | Not built here: shadows are the shell's (`lintel-shell`, `lintel-render`) |
| Full screen hiding the bar and revealing it at the top edge | Not built |

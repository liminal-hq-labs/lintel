# macOS

Placeholder, unverified. Nothing here has run on a Mac, and there is no macOS CI job.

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

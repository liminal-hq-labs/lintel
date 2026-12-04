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
- **Metal through wgpu.** The GPU backend should work unchanged; needs a check of the surface's alpha mode and of ProMotion pacing.
- **Text input.** Input methods through winit's IME events, dead keys, and the Command-key shortcuts (Cmd+C, Cmd+V, Cmd+Q) in place of Control.
- **Appearance.** Light and dark from `NSApplication.effectiveAppearance`, the accent colour, reduced motion, text size and increased contrast, with change notification.
- **Accessibility.** accesskit's macOS adapter through accesskit_winit.
- **CI and goldens.** A macOS job, signed and notarised builds and a golden check on Apple Silicon, once the half is real.

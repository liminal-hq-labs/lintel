# Lintel hand-over: pictures, gradient, window icon and F6 regions

The change is on `main` (merge commit `dfd2651`, from `feat/images-icon-focus`, four commits). Lintel had no remote when it landed, so nothing is pushed. It answers the request from the Remix Builder app (`liminal-hq-labs/remix-builder`, `docs/lintel.md` there). The app already uses it: pictures, the gradient logo, the window icon with the app id `hq.liminal.RemixBuilder`, and F6 regions.

## What changed

| Piece | Where | Decision |
|---|---|---|
| `Image::from_rgba8`, `ImageFilter`, shared averaging, `DisplayList::image_with` | `lintel-scene`, both backends in `lintel-render` | UIK-231 |
| `PaintCx::image`, `image_with`, `Picture` widget | `lintel-core/src/widget.rs`, `lintel-widgets/src/picture.rs` | UIK-232 |
| `PaintCx::fill_brush`, `fill_linear_gradient` | `lintel-core/src/widget.rs` | UIK-233 |
| `WindowConfig::icon`, `WindowIcon`, `ChildSpec::icon` | `lintel-shell` | UIK-234 |
| `Element::region`, F6 and Shift+F6, `Command::FocusRegion`, landmarks | `lintel-core/src/region.rs` and friends | UIK-235, UIK-236 |

## API

```rust
// lintel_scene::image
Image::from_rgba8(width: u32, height: u32, straight: &[u8]) -> Option<Image>   // premultiplies
Image::new(width, height, premultiplied) -> Option<Image>                      // as before
enum ImageFilter { Smooth /* default */, Nearest }
DisplayList::image(image, dest)                       // smooth, unchanged signature
DisplayList::image_with(image, dest, filter)
// Item::Image { image, dest, filter }  (new field: hand-built items need it)

// lintel_core::widget::PaintCx
fn image(&mut self, image: &Image, dest: Rect)
fn image_with(&mut self, image: &Image, dest: Rect, filter: ImageFilter)
fn fill_brush(&mut self, shape: impl Into<Shape>, brush: impl Into<Brush>)
fn fill_linear_gradient(&mut self, shape: impl Into<Shape>, from: Point, to: Point, stops: &[(f32, Rgba)])

// lintel_widgets::picture
Picture::new(Image).label(UiText).filter(ImageFilter).fit(Fit::{Contain, Stretch})   // Into<Element>

// lintel_shell
WindowIcon::new(width, height, impl Into<Arc<[u8]>>) -> Option<WindowIcon>   // straight RGBA8
WindowConfig { icon: Option<WindowIcon>, app_id, .. }   // ChildSpec { icon: Option<WindowIcon>, .. }

// lintel_core
Element::region(Region::new(name, UiText).landmark(Landmark::Navigation))
Command::focus_region("content")        // Command::FocusRegion(String)
enum Landmark { Region, Navigation, Main, Banner, ContentInfo, Complementary, Search }
```

## How the app adopts each piece

1. **Pictures.** In `apps/remix-app/src/widgets/image.rs`, `draw_picture` becomes `cx.image(&image, area)` (or `image_with(.., ImageFilter::Nearest)` for the test-boot and mock pictures). Build the `Image` once per picture with `Image::from_rgba8(w, h, &picture.rgba)` and keep it (it is an `Arc`, so cloning per frame is free), not `Image::new`, which expects premultiplied bytes. Delete `Grid`, `blocks`, the memory, `MAX_CELLS`, `CARD_CELLS` and `PREVIEW_CELLS`. The pattern pictures no longer need to shrink to the card first: a 1024 by 768 picture into 165 by 124 is averaged by Lintel (the cache keeps the averaged copy per picture and size). The `Picture` widget can replace the app's `ImageView` where a box and a label are enough; give meaningful pictures a `label`.
2. **Gradient.** `paint_logo`'s band loop becomes one `cx.fill_linear_gradient(Shape::rounded(rect, r), from, to, &[(0.0, a), (1.0, b)])`. For a radial or sweep gradient build a `peniko`/`lintel_scene::paint::Gradient` and call `fill_brush`. Not done: gradient strokes, round caps on strokes (item 4 of the request).
3. **Window icon.** In `main.rs`, add `icon: WindowIcon::new(w, h, rgba)` to the `WindowConfig` (straight RGBA8 from the logo drawing; it must be straight, not the CPU renderer's premultiplied output, so un-premultiply with `Frame::to_straight` or draw to a straight buffer). Wayland shows the desktop file's icon instead, so also set `app_id` to `hq.liminal.RemixBuilder` (the desktop file's name without `.desktop`), or keep `remix-builder` and add `StartupWMClass=remix-builder` to the desktop file. The first is the better fit on Wayland, which matches `app_id` to the file name. X11 sets the class from the same field.
4. **F6.** Wrap the three parts in `.region(Region::new("sidebar", UiText::..).landmark(Landmark::Navigation))`, `"content"` (`Main`) and `"status"` (`ContentInfo`). F6 and Shift+F6 then work with no handler. `Ctrl+L` and `Ctrl+F` can return `Task::command(Command::focus_region("log"))` from `update`; the log and the filter field need a region (or the filter's own region) to name. Regions need labels from the app's catalogue, as any name does. Remember a region with nothing focusable is skipped, so a status bar of plain text will not be visited.

## For Lintel's lead to review

- **`Item::Image` gained a field.** Hand-built items and `match` arms need `filter`. `DisplayList::image` is unchanged and smooth. This is the only source break; the Remix app builds against none of it (checked by reading its `WindowConfig` and `Command` uses; the app itself was not built against the branch).
- **Averaging lives in `lintel-scene`** (`Image::downscaled`, `ImageFilter::resample_size`) and both backends call it, so the platform-free crate gained about 150 lines of pixel code. An alternative is a trait in `lintel-render`; I kept one implementation so CPU and GPU cannot disagree.
- **Smooth picture sizes are decided in device pixels,** so a 2x display gets a 2x sharper picture. A picture drawn at a fractional position is still resampled bilinearly (not snapped to the pixel grid).
- **Contain is the `Picture` default,** so a picture is never silently distorted.
- **No PNG or JPEG decoding.** The request called it optional; adding a decoder to a crate with no platform dependency seemed wrong. A `lintel-image` crate would be the place.
- **F6 is core's, not a widget's.** A widget that consumes F6 keeps it. A region with no focusable widget is skipped (a status bar of text is not visited).
- **`Landmark` instead of accesskit `Role`** so apps need no accesskit dependency.
- **The window icon cannot change after the window opens.** Wayland ignores it by design.
- **Size.** `cargo xtask size` CPU-only gallery: 12.38 MiB (12,976,504 bytes), budget 13.00 MiB, passing; the figure was 12.09 MiB before. The default (GPU) build's line was not seen in the output tail.

## Evidence and tests

- Goldens: `tests/golden/scene/pictures.{1x,2x}.png` (smooth shrink, smooth enlarge, nearest, rounded clip under a half opacity layer, tiny average), `tests/golden/widgets/picture.{1x,2x}.png` and `.a11y.txt`, `tests/golden/app/regions.a11y.txt`. All were viewed. No existing golden changed.
- 754 tests pass under nextest (`ulimit -v 12000000`); `cargo fmt --check`, `clippy --workspace --all-targets -D warnings`, `check-headers`, `xtask check-i18n`, `check-tokens`, markdownlint and `xtask size` pass.
- GPU parity on this machine's RADV adapter for the new goldens: max channel difference 2, 0.0000% over the limits.
- The gallery example `cargo run -p lintel-gallery --example pictures` was run on Xvfb with the CPU renderer: `_NET_WM_ICON` held the 64 by 48 icon, `WM_CLASS` the app id, and F6 and Shift+F6 moved between the sidebar and the content.

## Not verified

- Windows (icon, build), Wayland (the icon from the desktop file), a screen reader on the landmarks, the GPU backend on a real window (the shell still presents on the CPU), `make parity` in the pinned Docker image, and goldens regenerated in the Docker image (they were made on the host and the host goldens matched the existing ones byte for byte).
- The Remix Builder app on Wayland, on Windows and on a real GPU window: it runs the new calls on a private X display with the CPU renderer.
- Not done from the request: a picture slot on `DialogSpec`, making the SVG master parser public, stroke caps and joins. Not done from the wanted-fixes list: items 2 and 4 to 12.

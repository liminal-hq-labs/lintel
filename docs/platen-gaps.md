# Platen's gaps, filled in Lintel

Platen (`liminal-hq-labs/platen`, a scanning app on Lintel) listed what it needs and Lintel lacks in its `docs/lintel-gaps.md` (G1 to G22) and `docs/ui.md`. The owner's call (Platen's ORCH-5) is that the gaps are filled here, in Lintel, under Lintel's rules; Platen's app-local fallbacks (its PLT-21) stay only for what cannot ship in time. This page is the plan: what is built and what is not, the contract of each piece, the order, and how Platen swaps its fallbacks out. The packages and their builder briefs are in [work-packages.md](work-packages.md) ("Platen's gaps"); the decisions are UIK-261 to UIK-273 and UIK-290 to UIK-295.

Nothing here is built yet. Each package replaces its "Not built yet" line in `SPEC.md` with the behaviour it shipped.

## The list, challenged

Platen's twenty-two gaps become twelve packages. Some gaps are one widget, some are not worth building now, and Platen's `ui.md` needs three things the gaps list missed (icon buttons and a toolbar, per-region processed previews, and label wrapping as a P0 need rather than polish). G18 to G22, added by Platen for live per-selection adjustment (its P6), mostly widen contracts already planned; only window-blur releases and frame stamps needed a package of their own (WP-UIK-29).

| Platen gap | Decision | Package | Needed by Platen | Also useful to |
| --- | --- | --- | --- | --- |
| G1 Image viewer with zoom, pan and marquees | **Build**, as two packages: the marquee model (pure geometry, testable alone) and the viewer widget | WP-UIK-19, WP-UIK-20 | P2 (also P5's detected selections, P6's adjusted preview) | Folio (its spread canvas has rotatable frames and zoom) |
| (new) Per-region processed preview | **Build** into the viewer: overlays clipped to a marquee (Platen's per-selection adjustments, shown live; "Before" is the overlay left out) | WP-UIK-20 | P6 | Folio (a frame's adjusted picture) |
| G2 Cursor shapes from a widget | **Build** in core and the shell's shared files; no `Platform` change | WP-UIK-18 | P2 polish; the split pane and slider use it | Every app (text fields want an I-beam) |
| G9 Double-click and press-and-hold | **Build** the click count; **drop** long press (nothing in `ui.md` uses it; a held control is `Button::on_hold`, section 8) | WP-UIK-18 | P2 polish, J2's reset | Remix Builder (its chooser's double-click), every list |
| (new) Wheel position | **Build**: zoom about the pointer needs it | WP-UIK-18 | P2 | Folio |
| G16 Label wrapping at the container's width | **Build**, opt in per label | WP-UIK-18 | **P0**: the settings column puts labels above controls so en-XA strings wrap | Remix Builder (its gaps 9 and 10: dialogs, sidebar) |
| G8 Partial image updates | **Build** `LiveImage`; rows and rectangles mark what changed | WP-UIK-21 | P2 at high preview resolution, P6 | Folio (live picture edits) |
| G13 Drawn field description and error | **Build** with the number field (both edit `text_field.rs`) | WP-UIK-23 | P1 (hints), P4 (template errors) | Remix Builder (its gap 8) |
| G4 Number field | **Build** | WP-UIK-23 | P1 | Folio (sizes and positions in its inspector) |
| G3 Slider | **Build**, with an optional number field partner and tick labels | WP-UIK-25 | P1 (ranged device options), P6 | Folio (its settings sliders) |
| G5 Collapsible section | **Build** | WP-UIK-24 | P1 | Folio's inspector, Remix Builder's long forms |
| G6 Split pane | **Build** | WP-UIK-24 | P0 polish | Folio, Remix Builder |
| G7 Horizontal scrolling | **Build** two-axis scrolling in core and the scroll view | WP-UIK-26 | P2 (strip), narrow windows | Remix Builder (its gap 11) |
| (new) Icon buttons, canvas glyphs and a toolbar | **Build**: the tool strip is icon buttons in one Tab stop, and Area's rotate and orientation switches are icon segments | WP-UIK-22 | P2 (P0 draws the strip as a placeholder) | Folio, Remix Builder |
| G15 Thumbnail grid and strip | **Build** | WP-UIK-28 | P2 (Items view), P7 (page strip with reorder) | Folio (page strip), Remix Builder (pattern pictures) |
| G10 App catalogue hook | **Build** | WP-UIK-27 | P0 (removes a copied file) | Remix Builder (its gap 2) |
| G11 Exported text adapter | **Build** with G10 | WP-UIK-27 | P0 (removes a copied file) | Remix Builder, the gallery (UIK-186) |
| G12 Combo box | **Not now.** `ui.md` S6 already specifies a dropdown of common values ending in "Custom…" that reveals a number field, which needs no new widget | — | — | Revisit when a second app needs free entry with suggestions |
| G14 Drag a file out of the window | **Not now.** Needs a drag source on Wayland, X11 and Windows through the `Platform` seam, for a P8 nicety; Platen has "Open folder" and "Copy path" | — | — | — |
| G18 Image layers in the viewer | **Covered** by `RegionOverlay` (section 3), widened: an `opacity` per overlay, the order given is the drawing order, and each overlay is cached on its own image so replacing one touches nothing else (UIK-290) | WP-UIK-20 | P6 | Folio |
| G19 Cheap fast-changing images | **Covered** by `LiveImage` (section 4), widened: a steady stream of writes allocates nothing, `resize` keeps the id, and a live image holds one cache entry. Plain images were never hashed: the caches key them by the address of their bytes (UIK-291) | WP-UIK-21 | P6 at large selections | Folio |
| G20 Key release, or a held state | **Mostly covered.** Core already delivers key releases (`KeyEvent::pressed` is `false`, bubbling like a press), so `Button::on_hold` with Space works as planned; added: repeats ignored, and `Shortcuts::bind_hold` for a held shortcut (Platen's `\`) in WP-UIK-22. **New:** core sends releases for held keys and the pressed pointer when the window loses the focus, so a hold never sticks (WP-UIK-29) (UIK-292) | WP-UIK-22, WP-UIK-29 | P6 polish | Every app with a held control |
| G21 Slider extras | **Mostly covered** by section 7 (`on_change` while dragging, `on_commit` on release, `reset_to` on double-click); added: a reference `marker`, an inline label that falls back to label-above, and a trailing slot for a reset button in the row (UIK-293) | WP-UIK-25 | P6 | Folio |
| G22 Input-to-frame timing in the harness | **Build**: `App::frame_stamp`, recorded with each frame's time in the drive interface's frame log, and a `wait_for` that returns the first frame carrying a stamp (UIK-294) | WP-UIK-29 | P6's latency gate | Every app with a latency budget |
| G17 GPU frames presented by the shell | **Not here.** It is Lintel's own roadmap item (the shell draws on the CPU, `SPEC.md` "What the shell presents today"), and Platen's budgets assume the CPU | — | — | — |
| (seen in `ui.md`, per-selection adjustments) A levels strip: a histogram with three draggable markers | **Not now.** It is specific to Platen; it stays app-local, built from three `Slider`s' semantics, and moves here if a second app needs a multi-thumb slider | — | — | — |
| (seen in `ui.md`) A row pinned under a section's heading while the column scrolls | **Not now.** Core has no sticky positioning; Platen keeps the scope row outside the scrolling body | — | — | — |
| (seen in `ui.md`) A status dot inside the scanner dropdown | **Not now.** Platen draws a 6 px dot beside the field; a dot on `DropdownOption` can come later | — | — | — |

## Conventions every contract follows

- **Controlled.** The app owns values (the view's zoom, the marquees, the number, the open state, the divider position); the widget reports changes through `on_*` callbacks that return the app's message. A widget keeps only what is transient (a drag in progress, a draft being typed, a hovered handle) in core's state map, keyed by its path and `.key()`.
- **Text is `UiText`.** Labels, names, descriptions and units come in as `UiText`; built-in strings (the steppers' names, "Selections") are catalogue keys under the widget's own prefix (`image_view.*`, `number_field.*`, …), each with a `# translator:` note.
- **Roles, not colours.** Every colour is a theme role; the only values a widget defines are relative ones (a dim's opacity, a line's width).
- **Right to left.** Widget chrome mirrors (chevrons, steppers, thumbs, a slider's minimum); content does not (a picture, a marquee's coordinates, arrow keys that move content).
- **One module per widget**, registered once (see "Shared files"), with a gallery section, widget goldens at 1x and 2x, en-XA and ar-XB goldens, an accessibility golden, and `assert_a11y`.
- **Budgets** are checked by a release-mode test under `ulimit -v` and `timeout`, like `make lists-budget`, and each package records its effect on the gallery's binary size (`cargo xtask size --report`).

## 1. Core input: click count, pointer position, cursors, wrapping (WP-UIK-18)

**Built** (see `SPEC.md`, "Platen's additions", and UIK-274 for the details the contract left open); the contract below is what shipped.

Small additions to `lintel-core`, the shell's shared files and the harness. They are accessors and a default trait method, so no existing match on `WidgetEvent` changes and no golden changes (UIK-263, UIK-264).

### Click count

```rust
impl<Msg> EventCx<'_, Msg> {
	/// 1 for a single press, 2 for the second press of a double click, 3 for a triple. Valid while
	/// handling `PointerDown`, `PointerUp` and `Click`; 0 otherwise.
	pub fn click_count(&self) -> u8;
}
```

- Core counts presses of the same button on the same widget within 500 ms and 6 logical pixels of the last one (the title bar's `DOUBLE_CLICK` and `DOUBLE_CLICK_SLOP`, moved to `lintel-core` as constants the title bar may later reuse), timed on the runtime's clock so `Harness::advance` drives it.
- The desktop's own double-click time is not read yet (it would be a new `Appearance` field filled by both shell halves); the constant is the default.
- Press-and-hold is not built.

### Pointer position

```rust
impl<Msg> EventCx<'_, Msg> {
	/// Where the pointer is, in logical window coordinates, if it is over the window.
	pub fn pointer(&self) -> Option<Point>;
}
```

A wheel event carries no position today; this answers it for every event.

### Cursor shapes

```rust
pub enum CursorShape {
	Default, Pointer, Text, Crosshair, Move, Grab, Grabbing, NotAllowed,
	ResizeEw, ResizeNs, ResizeNwse, ResizeNesw, ResizeColumn, ResizeRow,
}

pub trait Widget<Msg> {
	/// The cursor this widget wants with the pointer at `pos` (window coordinates). Core asks the
	/// widget holding a pressed pointer first, else the innermost widget under the pointer and then
	/// its ancestors; the first `Some` wins, else `Default`.
	fn cursor(&self, _cx: &CursorCx<'_>, _pos: Point) -> Option<CursorShape> { None }
}

pub struct CursorCx<'a> { /* rect(), state::<T>(), interaction(), modifiers(), direction(), theme() */ }

impl<A: App> Runtime<A> { pub fn cursor(&self) -> CursorShape; }
```

- Core recomputes the cursor after every pointer, key (a held Space or Shift changes it) and rebuild event; it changes nothing else.
- `lintel-shell`: `Host` gains `fn cursor(&self) -> CursorShape` (default `Default`), and `app.rs` maps it to winit's `CursorIcon` after each event, calling `set_cursor` only when it changes. The shell's resize edges still win. No `Platform` trait change: winit sets cursors on Wayland (cursor-shape protocol or themed), X11 and Windows itself. The headless runner records it.
- `lintel-test`: `Harness::cursor()`, plus `Harness::double_click(x, y)`, `drag(from, to, steps)` and `press_button(x, y, PointerButton)` for the middle button.
- The text field's I-beam is left to its owner; `CursorShape::Text` exists for it.

### Label wrapping (G16)

```rust
pub struct Bounds { /* known_width, known_height, max_width, */ pub min_content: bool }

impl Label { pub fn wrap(self, wrap: bool) -> Label; }
```

- Core sets `min_content` when taffy asks for a leaf's min-content width (today that request arrives as "no width" and a label answers with its one-line width, which is why a long label widens the window; UIK-189).
- A label with `wrap(true)` answers min-content with its longest unbreakable run and wraps at the width layout then gives it, so in a column or a `minmax(0, 1fr)` cell it takes the container's width and grows downward. Without `wrap` nothing changes, so no golden moves. Struct literals of `Bounds` in Lintel gain `..Bounds::default()`.
- The gallery's `TEXT_WIDTH` work-around stays until a later change adopts `wrap`.

**Tests.** Core unit tests for the count (single, double, triple, too slow, too far, another button, another widget), the pointer accessor on a wheel, the cursor chain (capture wins, innermost wins, `None` falls through, Space held changes it); a harness test in `crates/lintel-test/tests/core_input.rs` that drives each through the harness and reads `Harness::cursor()`; a wrapping golden (`widgets/label-wrap-*`: a long en-CA and en-XA label in a 240 px column, LTR and ar-XB) and a test that a wrapped label in a narrow window keeps the title bar's buttons inside it. Every existing golden unchanged (`make goldens`). Budget: `make budget` still under 2 ms.

## 2. The marquee model (WP-UIK-19)

`lintel_widgets::marquee`: types and pure functions, no widget and no painting, so the geometry is tested on its own and the viewer stays about input and pixels (UIK-265). Coordinates are **content units**, whatever the app chooses (Platen: device millimetres; Folio: points). Angles are degrees, clockwise, about the rectangle's centre.

```rust
pub struct MarqueeId(pub u64);

/// A rectangle that may be turned: what the app stores.
pub struct MarqueeRect { pub centre: Point, pub size: Size, pub angle: f64 }
impl MarqueeRect {
	pub fn from_rect(rect: Rect) -> Self;      // angle 0
	pub fn corners(&self) -> [Point; 4];       // top-left first, clockwise, in content units
	pub fn bounds(&self) -> Rect;              // axis-aligned box around the corners
	pub fn contains(&self, p: Point) -> bool;
	pub fn to_local(&self, p: Point) -> Point; // into the rectangle's own unturned frame
}

/// How the app draws one marquee (the viewer reads these).
pub struct Marquee {
	pub id: MarqueeId, pub rect: MarqueeRect,
	pub chip: Option<UiText>,       // drawn in a small chip at the top start corner ("2")
	pub checked: Option<bool>,      // a tick box in the chip; None draws none
	pub turn: Quarter,              // an arrow in the chip toward the output's top edge
	pub name: UiText, pub description: Option<UiText>, // for assistive technology
	pub locked: bool,               // drawn, selectable, never moved or resized
}
pub enum Quarter { Up, Right, Down, Left }

pub struct MarqueeRules {
	pub bounds: Option<Rect>,       // every corner stays inside
	pub min_size: Size,             // in content units
	pub snap: Option<Size>,         // applied when a drag or nudge commits
	pub rotatable: bool,            // the rotate handle, free angle
	pub rotate_snap: f64,           // degrees for Shift (15); 0°, 90°, 180°, 270° always catch within 2°
	pub keep_aspect: bool,          // as if Shift were held
}

pub enum Handle { N, NE, E, SE, S, SW, W, NW, Rotate }
pub enum Hit { Nothing, Body(MarqueeId), Handle(MarqueeId, Handle), Tick(MarqueeId) }

/// Hit-test in content units; handles only on the active marquee; `slop` is the handle's hit
/// radius in content units (the viewer passes 12 logical pixels converted).
pub fn hit(marquees: &[Marquee], active: Option<MarqueeId>, p: Point, slop: f64) -> Hit;

pub struct Drag { /* what was grabbed, where, the originals, for a cancel */ }
impl Drag {
	pub fn begin(hit: Hit, at: Point, marquees: &[Marquee], selected: &[MarqueeId]) -> Option<Drag>;
	pub fn create(at: Point) -> Drag;                   // drawing a new rectangle
	/// The proposed rectangles: a body drag moves every selected unlocked marquee; a handle
	/// resizes (Shift keeps proportions, Alt from the centre) in the rectangle's own frame, so a
	/// turned rectangle resizes along its own sides; Rotate turns about the centre.
	pub fn update(&self, at: Point, mods: Modifiers, rules: &MarqueeRules) -> Vec<(MarqueeId, MarqueeRect)>;
	pub fn commit(&self, at: Point, mods: Modifiers, rules: &MarqueeRules) -> Vec<(MarqueeId, MarqueeRect)>; // snapped
}

pub enum Nudge { Move, Resize }    // Resize moves the bottom-right corner in content space
pub fn nudge(rect: MarqueeRect, dx: f64, dy: f64, how: Nudge, rules: &MarqueeRules) -> MarqueeRect;
pub fn constrain(rect: MarqueeRect, rules: &MarqueeRules) -> MarqueeRect;
/// The direction a handle points on screen once the rectangle is turned, in degrees, for the
/// viewer to pick a resize cursor.
pub fn handle_direction(handle: Handle, angle: f64) -> f64;
```

- Constraining a turned rectangle keeps its four corners inside `bounds`, moving it before shrinking it; a rectangle smaller than `min_size` grows about its centre.
- `Modifiers` is core's; the module needs nothing from WP-UIK-18.

**Tests.** Unit tests per function, and property tests (a small hand-rolled generator, no new dependency): a constrained rectangle never leaves the bounds; resize then the inverse resize is the identity within one snap step; a move of a turned rectangle keeps its size and angle; rotation snapping lands on the angles promised; the hit order (handle, then tick, then the topmost body, the active one counting as topmost). Budget: `hit` over 50 marquees under 20 µs.

## 3. The image viewer (WP-UIK-20)

`lintel_widgets::image_view::ImageView`: a picture in a viewport with zoom and pan, and a marquee layer over it (UIK-266, UIK-267).

### Contract

```rust
pub enum Zoom { Fit, Fill, Scale(f64) }    // Scale: logical pixels per picture pixel (1.0 is 100%)
pub struct View { pub zoom: Zoom, pub centre: Option<Point> } // centre in content units; None centres
impl View {
	pub fn step(self, steps: i32, anchor: Option<Point>, geometry: &ViewGeometry) -> View; // × 1.25 per step, about an anchor
	pub fn fit_rect(rect: Rect, geometry: &ViewGeometry) -> View;                        // zoom to a selection
	pub fn resolve(&self, geometry: &ViewGeometry) -> Transform;
}
pub struct ViewGeometry { pub viewport: Size, pub content: Size, pub pixels_per_unit: f64, pub limits: (f64, f64) }
pub struct Transform { /* scale and offset */ }
impl Transform { pub fn to_screen(&self, p: Point) -> Point; pub fn to_content(&self, p: Point) -> Point; pub fn scale(&self) -> f64; }

pub struct RegionOverlay {
	pub image: Image,                   // the processed pixels for this region, straight alpha kept
	pub place: MarqueeRect,             // where the image lies, in content units (may be turned)
	pub clip: Option<MarqueeId>,        // clip to that marquee's current (even mid-drag) outline
	pub opacity: f32,                   // 0.0 to 1.0; 1.0 draws without a layer (a draft cross-fading to the full result)
}
impl RegionOverlay { pub fn new(image: Image, place: MarqueeRect) -> Self; } // clip None, opacity 1.0

pub enum EmptyDrag { Draw, Pan, Nothing }

pub enum MarqueeEvent {
	Changing(Vec<(MarqueeId, MarqueeRect)>),  // during a drag: for readouts; the app may ignore it
	Changed(Vec<(MarqueeId, MarqueeRect)>),   // a drag or nudge committed, constrained and snapped
	Cancelled,                                 // Escape during a drag: nothing changed
	Create(MarqueeRect),                       // a drawn rectangle, committed; the app adds it (or refuses)
	Activate(Option<MarqueeId>),
	Select(Vec<MarqueeId>),                    // Ctrl+click or Shift+click
	Remove(Vec<MarqueeId>),                    // Delete or Backspace on the selection
	Toggle(MarqueeId),                         // Space, or a click on the chip's tick
	Open(Option<MarqueeId>),                   // double-click or Enter; None on empty content
}

impl<Msg> ImageView<Msg> {
	pub fn new(label: UiText, content: Size) -> Self;            // a group named `label`
	pub fn picture(self, image: Image, place: Rect) -> Self;     // place in content units
	pub fn picture_label(self, label: UiText) -> Self;           // an Image node for the picture
	pub fn pixels_per_unit(self, ppu: f64) -> Self;              // picture pixels per content unit: defines 100%
	pub fn rows_ready(self, rows: Option<u32>) -> Self;          // picture rows that are valid; below, the glass tone
	pub fn scan_line(self, on: bool) -> Self;                    // a 2 px accent line at the last ready row
	pub fn nearest_above(self, scale: f64) -> Self;              // hard pixels above this zoom (default 4.0)
	pub fn empty_text(self, text: UiText) -> Self;               // centred on the glass with no picture
	pub fn view(self, view: View) -> Self;
	pub fn limits(self, min: f64, max: f64) -> Self;             // default 0.1 to 16.0
	pub fn marquees(self, marquees: Vec<Marquee>) -> Self;
	pub fn active(self, id: Option<MarqueeId>) -> Self;
	pub fn selected(self, ids: &[MarqueeId]) -> Self;            // the active one is always selected
	pub fn rules(self, rules: MarqueeRules) -> Self;
	pub fn nudge_steps(self, small: f64, large: f64, fine: f64) -> Self; // content units: arrows, Shift, Ctrl
	pub fn empty_drag(self, what: EmptyDrag) -> Self;            // default Draw
	pub fn dim_outside(self, opacity: Option<f32>) -> Self;      // Platen: Some(0.35)
	pub fn show_marquees(self, show: bool) -> Self;              // hidden while a preview runs
	pub fn overlays(self, overlays: Vec<RegionOverlay>) -> Self;
	pub fn marquee_label(self, label: UiText) -> Self;           // the name of the marquees' list node
	pub fn on_view(self, f: impl Fn(View) -> Msg + 'static) -> Self;
	pub fn on_marquee(self, f: impl Fn(MarqueeEvent) -> Msg + 'static) -> Self;
	pub fn on_context(self, f: impl Fn(Option<MarqueeId>, Point, Point) -> Msg + 'static) -> Self; // window and content points
	pub fn on_pointer(self, f: impl Fn(Option<Point>) -> Msg + 'static) -> Self; // content point under the pointer, at most once a frame
}
```

### Behaviour

- **Painting.** A clip to the widget's box; the surround in `surface.app` in dark themes and `surface.panel` in the light theme (neutral, never the accent); the content rectangle in `surface.glass` with a 1 px `border.default` hairline; the picture through `PaintCx::image_with` into `place` (smooth, or nearest above `nearest_above`), clipped to the ready rows when `rows_ready` is set, with the scan line in `accent.accent`; overlays drawn over the picture and under the marquees, in the order given (the last on top), each clipped to its marquee's outline (a path) or to its own place, and wrapped in `PaintCx::push_layer(opacity)` only when its opacity is below 1.0.
- **Dim outside.** With at least one marquee, a fill of black at the given opacity over the content, then the glass, picture and overlays drawn again under each marquee's outline as a clip. This needs no blend mode in the scene and is right where marquees overlap; its cost is proportional to the marquees' area.
- **Marquees.** Each outline is a 1 px light line over a 1 px dark line (`text.bright` over `surface.deep`), offset by one pixel, so it shows on any picture. Inactive ones are dashed (dash segments built as one path; the scene has no dash), the active one solid in `accent.accent` with eight 10 px square handles and, when `rules.rotatable`, a rotate handle on a 20 px stem above the top edge. The chip (`surface.raised`, `text.primary`, `radius.sm`) sits at the rectangle's top start corner in the reading direction and holds the tick box, the text and the turn arrow. A locked marquee draws no handles.
- **Pointer.** On the active marquee's handle: resize or rotate. On a body: activate (click), move (drag); Ctrl or Shift click changes the selection. On empty content: `EmptyDrag` (Draw makes a `Create`, Pan pans). Middle drag, or Space held with a primary drag, always pans. Secondary click: `on_context`. Double-click (WP-UIK-18's count): `Open`. Escape during a drag: `Cancelled`, and the rectangles go back. During a drag the widget draws the proposal from its own state and sends `Changing`, so a drag costs no app rebuild; on release it sends `Changed` (or `Create`) with the committed, snapped rectangles.
- **Cursors.** Over a handle, the resize cursor nearest `handle_direction`; over the rotate handle, `Grab`; over a body, `Move`; over empty content with `Draw`, `Crosshair`; panning, `Grabbing`; with Space held, `Grab`.
- **Wheel.** Ctrl+wheel zooms by 1.25 per notch about the pointer (`EventCx::pointer`); the wheel pans vertically, Shift+wheel and a horizontal delta pan sideways. `on_view` reports the new `View`; a zoom from `Fit` or `Fill` becomes `Scale` of what was shown.
- **Scroll indicators.** When the content is larger than the viewport, a thumb on each overflowing axis, at the end edge (the start edge in right to left), draggable as the scroll view's is.
- **Keyboard** (the viewer is one Tab stop):

| Keys | With an active marquee | With none |
| --- | --- | --- |
| Arrows | Move the selection by the small step (Shift: large; Ctrl: fine) | Pan by a tenth of the viewport (Shift: a page) |
| Alt+arrows | Resize from the bottom-right corner in content space, same steps | — |
| Tab, Shift+Tab | Next and previous marquee in the order given, then out of the viewer | Activate the first (or last) marquee, or leave when there are none |
| Delete, Backspace | `Remove` the selection | — |
| Space | `Toggle` the active marquee when it has a tick box | — |
| Enter | `Open(active)` | — |
| Escape | Cancel a drag only, so the app's own Escape still works | Not consumed |
| Home, End | Activate the first and last marquee | — |

Arrows are physical in content space in every locale, because the picture does not mirror. Zoom keys (Ctrl+=, Ctrl+−, Ctrl+0) are the app's shortcuts, built on `View::step` and `Zoom::Fit`.

- **Accessibility.** The root is a focusable `Group` named by `label`. Its parts: the picture, an `Image` named by `picture_label` when given; a `ListBox` named by `marquee_label` (default the catalogue's "Selections") holding one `ListBoxOption` per marquee with its `name`, `description`, position in the set and the set's size, `selected` for the selection, `toggled` for the tick when there is one, and `Focus` and `Click` actions (both activate). The root's active descendant is the active marquee. Announcing a keyboard move is the app's (Platen announces at most once a second).
- **Right to left.** Chrome mirrors (the chip's corner, the scroll indicators); the picture, the content coordinates and the arrow keys do not.

### Per-region processed previews

Platen applies adjustments per selection, live, on the preview raster. The viewer draws each result as a `RegionOverlay`: the app computes the adjusted pixels for a selection's bounding box (from the preview raster, on a worker), and hands the viewer an `Image` placed on that box and clipped to the marquee, so the overlay follows the marquee while it is dragged and the area outside shows the raw preview. An overlay's image may be a `LiveImage` snapshot (section 4), so a worker that recomputes a band of rows uploads only those. Whole-picture tiles were considered and not taken: a per-marquee overlay is the shape of the problem, costs nothing when there are no adjustments, and needs no tiling in the scene.

- **Layers, each on its own (Platen's G18).** Overlays are independent layers in picture (content) coordinates: zero or more, each its own `Image`, drawn in the order given, moving with zoom and pan. Replacing one overlay's image leaves the others' prepared pixels in the backends' caches, because each is cached by its own image (by the address of its bytes, or by its `LiveImage` id), so the cost of a replacement is that one image's prepare. The app decides the order: Platen puts the active selection's overlay last, so the overlap shows it.
- **Opacity.** `opacity` below 1.0 fades one overlay (Platen's cross-fade from a half-scale draft to the full result is two overlays for one marquee, the full one fading in). It needs no scene change: `Layer` already carries an opacity.
- **Nothing else is needed for "Before" or "Show adjustments" off**: the app leaves the overlay out. Turned drawing of a layer is offered by `place` but Platen does not need it (it bakes a turned selection into an upright image with alpha and passes an unturned `place`).

### Tests, gallery and budgets

- **Tests** (`crates/lintel-test/tests/image_view.rs`): `Transform` round trips and zoom about a point keeping that point fixed; fit and fill for wide and tall content; every row of the keyboard table; drag a handle, a body, a turned rectangle's handle, the rotate handle (with Shift snapping), draw a new rectangle, Escape mid-drag, Ctrl-click selection, a double-click `Open`; the cursor over each zone (`Harness::cursor`); `Changing` during and one `Changed` after a drag; marquees hidden while `show_marquees(false)`; an overlay clipped to a moving marquee; three overlays drawn in the order given, one at opacity 0.5; replacing one overlay's image leaves the other two prepared (a cache counter on the CPU backend, read in the test); the accessibility tree; a drive-interface test that drags a handle with `act` `drag` and reads the new rectangle through an app-registered action.
- **Goldens** (`tests/golden/widgets/image_view-*`, 1x and 2x): empty glass with its text; a picture at fit; partly ready with the scan line; three marquees (one turned, one locked, one active with handles) with the dim; an overlay; two overlapping overlays, the top one at opacity 0.5; above 400% (nearest); en-XA and ar-XB; afterglow-light. Plus the accessibility golden.
- **Gallery**: the Canvas page, the image viewer section: a generated test picture (no binary asset; the picture is computed like `picture.rs`'s test scene), three marquees, the dim switch, zoom buttons and a readout label showing `on_pointer` and the active rectangle.
- **Budgets** (`make image-view-budget`, a release test): a frame while dragging a handle, with a 1 megapixel picture drawn smaller than itself and 50 marquees, at 1280 × 800 1x on the CPU backend (fast mode): p95 8 ms (the toolkit's full-redraw budget, `SPEC.md` "Limits"). A frame with a new 1 megapixel `Image` each frame (a preview filling in, without `LiveImage`): p95 16 ms. Platen's live case (UIK-290): three overlays of 512 × 512 over the 1 megapixel picture, one replaced by a new plain `Image` every frame while a second marquee is dragged: p95 8 ms. Binary growth of the gallery: under 150 KB.

## 4. Live images (WP-UIK-21)

`lintel_scene::image::LiveImage`: a picture the app changes a part of at a time, which both backends update without starting over (UIK-268).

```rust
pub struct LiveImage { /* id: u64 (never reused), width, height, pixels, generation, history */ }
impl LiveImage {
	pub fn new(width: u32, height: u32, fill: [u8; 4]) -> LiveImage;          // straight RGBA
	pub fn write_rows(&mut self, first_row: u32, straight: &[u8]) -> Range<u32>; // whole rows; premultiplied on the way in
	pub fn write_rect(&mut self, rect: (u32, u32, u32, u32), straight: &[u8]); // x, y, width, height
	pub fn resize(&mut self, width: u32, height: u32, fill: [u8; 4]);          // same id; all changed; reuses the buffer when it fits
	pub fn generation(&self) -> u64;
	pub fn image(&self) -> Image;   // a snapshot: shares the pixels and carries the id, generation and recent changes
}
impl Image { pub fn live(&self) -> Option<&LiveTag>; }
pub struct LiveTag { pub id: u64, pub generation: u64 /* plus the changed row bands of the last 32 generations */ }
```

- **What changes.** Each write bumps the generation and records the row band it touched (`write_rect` records its rows). The history keeps 32 generations; a backend further behind than that prepares the whole image again.
- **Memory.** Pixels are copy on write: a write while a snapshot is still held (the display list the drive interface keeps) copies once, which is a memory copy (about 0.3 ms for a megapixel), not a premultiply, decode or resample.
- **No allocation in a steady stream (Platen's G19).** A live image keeps one spare buffer. A write while the current buffer is shared moves to the spare when no snapshot holds it any more (`Arc::get_mut` succeeds), copying the current pixels into it first unless the write covers the whole image; so replacing a selection's tile 30 times a second swaps between two buffers and allocates nothing once both exist. `resize` allocates only when the new size is larger than both buffers' capacity (a selection dragged bigger), and keeps the id so the cache entry is replaced, not added.
- **One cache entry per live image.** Today both backends key a plain image by the address of its bytes and clear the whole cache when it reaches 256 entries, holding every replaced picture's bytes until then (read from `cpu.rs` and `gpu/translate.rs`). A live image's entry is keyed by its id and drawn size and is updated in place on a new generation, so a fast-changing picture never grows the cache. Plain images keep their key; their entries not drawn in the last 120 renders are dropped before the limit is reached, so an app that replaces plain images (Platen before it adopts `LiveImage`) does not hold up to 256 stale pictures or evict its base picture in one clear.
- **Backends.** A live image is cached by its id and drawn size, not by the address of its bytes. The CPU backend, seeing a newer generation, prepares only the changed rows: copied 1:1, or, for a picture drawn smaller than itself, the output rows whose source span meets a changed band, averaged again by `Image::downscaled_rows` (the same integer code as `downscaled`, so a band update is byte for byte a full one). The GPU backend draws the right pixels by uploading the whole image when the generation changes; vello 0.12 offers no partial texture update through its image API (read from its docs and not tried), so that is noted, not hidden.
- Plain `Image` is unchanged and its cache keeps its current key.

**Tests.** Scene unit tests: band downscale equals full downscale for random bands and sizes; history overflow falls back to a full prepare; copy on write leaves an old snapshot unchanged; the spare buffer is reused once the old snapshot is dropped; `resize` keeps the id and reuses a large enough buffer. Render tests: a live image written in eight bands renders the same bytes as the finished image built at once, on the CPU golden backend; GPU parity holds; a counter shows the CPU backend touched only the changed rows; 300 replacements of one live image leave the CPU cache at one entry for it; plain images not drawn for 120 renders are dropped. **Budget** (`make live-image-budget`): 64 new rows of a 1 megapixel picture drawn smaller than itself, prepare and draw at 1280 × 800 1x CPU: p95 4 ms for the prepare step. Platen's live case: a 512 × 512 live image rewritten whole 300 times, each followed by a CPU render with the previous display list dropped: p95 2 ms for write plus prepare, and **no allocation** inside `write_rect` or the CPU backend's prepare step after the first two writes (a counting `GlobalAlloc` in the test file, std only, read around those two calls; the rest of a render may allocate as it does today).

## 5. Text field hints and errors, and the number field (WP-UIK-23)

### Text field additions (G13)

```rust
impl<Msg> TextField<Msg> {
	pub fn hint(self, hint: UiText) -> Self;    // drawn muted under the field, and its description
	pub fn error(self, error: UiText) -> Self;  // drawn in the error tone under it; marks it invalid; read as its description
	pub fn suffix(self, unit: UiText) -> Self;  // a unit drawn inside the field's end ("dpi", "mm")
	pub fn on_commit(self, f: impl Fn(String) -> Msg + 'static) -> Self; // Enter or losing the focus, with the text
	pub fn draft(self, on: bool) -> Self;       // while focused the widget keeps the typed text itself
	pub fn spin(self, value: SpinValue) -> Self; // the node is a SpinButton with numeric value, minimum, maximum and step
}
pub struct SpinValue { pub value: f64, pub min: Option<f64>, pub max: Option<f64>, pub step: f64 }
```

`description` stays as it is (assistive technology only), so no golden changes; `hint` and `error` are new. In draft mode the typed text is dropped when the app's value changes, on commit and on Escape.

### Number field (G4)

```rust
pub struct NumberField<Msg>;
impl<Msg> NumberField<Msg> {
	pub fn new(label: UiText, value: f64) -> Self;
	pub fn range(self, min: f64, max: f64) -> Self;
	pub fn step(self, step: f64) -> Self;            // arrows, steppers, wheel
	pub fn big_step(self, step: f64) -> Self;        // Shift and Page keys (default ten steps)
	pub fn decimals(self, places: u8) -> Self;       // shown and rounded to
	pub fn snap(self, to_step: bool) -> Self;        // commit snaps to min + n × step
	pub fn unit(self, unit: UiText) -> Self;
	pub fn hint(self, hint: UiText) -> Self;
	pub fn error(self, error: UiText) -> Self;
	pub fn steppers(self, show: bool) -> Self;       // default true
	pub fn on_commit(self, f: impl Fn(f64) -> Msg + 'static) -> Self;
}
```

- A row: a `TextField` in draft mode with the unit as suffix and `spin` semantics, then two 16 px stepper buttons stacked at the end (the start in right to left), named "Increase {label}" and "Decrease {label}" from the catalogue, not Tab stops.
- **Keys** on the field: Up and Down step; Shift+Up and Shift+Down, Page Up and Page Down by the big step; Home and End go to the minimum and maximum when they exist (otherwise the caret moves as in any field); Enter commits; Escape drops the draft. The wheel steps only while the field has the focus.
- **Commit.** Parse (ASCII digits, `.` as the decimal separator, `,` also accepted; UIK-269), clamp to the range, snap if asked, round to the decimals, then `on_commit(value)`. Text that does not parse goes back to the last value and sends nothing.
- **Accessibility.** The focused node is the field, a `SpinButton` named by the label with the numeric value, minimum, maximum and step, and the unit in its value text ("300 dpi"); `SetValue` from assistive technology commits.

**Tests.** Keys and steps (including Shift, clamping, snapping, decimals), parse cases (`"12,5"`, `" 3 "`, `"abc"`), commit on blur, the draft surviving a rebuild and dropping on a new value, the stepper names, the `SpinButton` node. Goldens (`widgets/number_field-*`): rest, focused, with a unit, disabled, with a hint, with an error, en-XA, ar-XB. Also `widgets/text_field-hint` and `-error`. Gallery: Inputs page, the number field section (resolution with "dpi", a millimetre field with one decimal, an invalid one). Budget: a step under 1 ms from key to frame description.

## 6. Collapsible section and split pane (WP-UIK-24)

### Section (G5)

```rust
pub fn section<Msg: 'static>(
	title: UiText, open: bool, on_toggle: impl Fn(bool) -> Msg + 'static, body: Element<Msg>,
) -> Section<Msg>;
impl<Msg> Section<Msg> {
	pub fn trailing(self, element: Element<Msg>) -> Self; // a switch or a reset button in the heading row
	pub fn leading(self, element: Element<Msg>) -> Self;  // after the chevron, before the title (Platen's selection chip)
	pub fn summary(self, text: UiText) -> Self;           // one muted line under the title while closed
	pub fn description(self, text: UiText) -> Self;
}
```

- A 32 px heading row (an optional leading element, then the title in `ui-semibold` with the summary under it while closed, a 12 px chevron at the start that points to the end when closed and down when open, mirrored in right to left), then the body when open. The heading is a Tab stop; Enter and Space toggle; a click anywhere on the heading row except the trailing element toggles. The trailing element is its own Tab stop after the heading.
- **Accessibility.** The heading is a `Button` named by the title with `expanded` set, and it `controls` the body's node; the body is a `Group` named by the title.
- No animation (reduced motion or not): the body appears and goes at once.

### Split pane (G6)

```rust
pub fn split<Msg: 'static>(
	label: UiText, first: Element<Msg>, second: Element<Msg>, position: f32,
	on_resize: impl Fn(f32) -> Msg + 'static,
) -> Split<Msg>;
impl<Msg> Split<Msg> {
	pub fn limits(self, min_first: f32, max_first: f32, min_second: f32) -> Self; // logical px
	pub fn default_position(self, position: f32) -> Self; // what a double-click on the divider restores
	pub fn collapsed(self, first_hidden: bool) -> Self;
	pub fn step(self, px: f32) -> Self;                   // arrow keys (default 16; Shift 64)
}
```

- Horizontal only (the first child at the start side, so it mirrors in right to left). `position` is the first child's width in logical pixels. The divider is a 1 px `border.subtle` line with a 6 px hit area, a `ResizeColumn` cursor (WP-UIK-18), a drag that sends `on_resize` with the clamped width each move, a double-click that restores the default, and keyboard: it is a Tab stop; Left and Right move it by the step (swapped in right to left), Home and End to the limits, Enter toggles `collapsed` (when the app handles it).
- **Accessibility.** The divider is a `Splitter` named by `label` with the position as a numeric value between its limits.
- The window's own 6 px resize band wins near the window's edge, as it does for the scroll view's thumb.

**Tests.** Section keys, click areas, expanded state, trailing element focus order; split drag, limits, double-click reset, keys in both directions, the cursor. Goldens: `widgets/section-*` (open, closed, with a trailing switch, focused, ar-XB, en-XA with a long title wrapping, which uses `Label::wrap`), `widgets/split-*` (rest, focused divider, collapsed, ar-XB). Gallery: the Layout page, a settings-like column of three sections in a split beside a placeholder pane, and a wrapping hint. Budget: a divider drag frame within the toolkit's 8 ms.

## 7. Slider (WP-UIK-25)

```rust
pub struct Slider<Msg>;
impl<Msg> Slider<Msg> {
	pub fn new(label: UiText, value: f64, min: f64, max: f64) -> Self;
	pub fn step(self, step: f64) -> Self;
	pub fn big_step(self, step: f64) -> Self;              // Page keys (default a tenth of the range)
	pub fn ticks(self, ticks: Vec<(f64, Option<UiText>)>) -> Self; // marks, with optional labels under them
	pub fn detent(self, value: f64) -> Self;               // the thumb catches within 2 px of it while dragged
	pub fn reset_to(self, value: f64) -> Self;             // a double-click on the slider returns here
	pub fn marker(self, value: f64, name: UiText) -> Self; // a reference mark (Platen: where Auto put it), named in the description
	pub fn label_inline(self, width: f64) -> Self;         // draw the label before the track when it fits in `width`, else above it
	pub fn value_text(self, text: UiText) -> Self;         // for assistive technology ("Brightness 20")
	pub fn invalid(self, invalid: bool) -> Self;
	pub fn on_change(self, f: impl Fn(f64) -> Msg + 'static) -> Self;  // while dragging and on each key
	pub fn on_commit(self, f: impl Fn(f64) -> Msg + 'static) -> Self;  // on release and on each key
}

/// A slider and a number field that show the same value, in one row (the field after the slider),
/// then an optional trailing element (Platen: a reset icon button), aligned to the track's row.
pub fn slider_with_field<Msg: 'static>(
	slider: Slider<Msg>, field: NumberField<Msg>, trailing: Option<Element<Msg>>,
) -> Element<Msg>;
```

- A 4 px track (`border.default`), the filled part in `accent.accent` from the minimum (or from the detent when there is one, so −100 to 100 fills from 0), a 14 px thumb, ticks under the track. The minimum is at the start side (mirrored in right to left).
- **Keys:** Left and Down step down, Right and Up step up (Left and Right swap in right to left), Page keys by the big step, Home and End to the ends. The wheel changes the value only while the slider has the focus. A press on the track moves the thumb there and starts a drag; the cursor is the default over the track and `Grab`/`Grabbing` on the thumb.
- **While dragging and on release (Platen's G21).** `on_change` fires for every value the thumb passes through while dragging (at most once a frame) and for each key; `on_commit` fires once on release with the final value, and for each key and wheel step. A double-click sends the `reset_to` value through both. Escape during a drag puts the value back and sends it through both.
- **Marker.** A 2 px by 8 px mark across the track at `value`, in `text.muted`, drawn under the thumb; the detent does not catch on it. Its name joins the slider's description ("Auto: 12"). One marker; more would be a list when a second app needs them.
- **Inline label (the one-row form).** Without `label_inline` the label is only the accessible name and the app places a visible label, as today. With it the slider draws its own label: when the label's one-line width fits in `width`, before the track on the same row (Platen: 96 px, a 28 px row); otherwise on its own line above the track, so long translations fall back to label-above without the app measuring text. The choice is made in the slider's measure from the width layout gives it, as a wrapping label does (UIK-264), so it follows the window.
- **Accessibility.** `Slider` role with the numeric value, minimum, maximum, step and the value text.

**Tests.** Keys (both directions), drag with the detent, a press on the track, double-click reset (through `on_change` and `on_commit`), Escape mid-drag, the marker drawn and in the description, the inline label in both forms (an en-CA label that fits and an en-XA one that does not, in the same 340 px column), wheel only when focused, `on_change` during and `on_commit` after, the paired field staying in step both ways. Goldens (`widgets/slider-*`): rest, focused, with ticks and labels, with a detent at the centre, with a marker, disabled, invalid, the pair, the one-row form with a reset button (label inline, and label above in en-XA), ar-XB, en-XA. Gallery: the Inputs page, the slider section (brightness −100 to 100 in the one-row form with a field, a centre detent, a marker and a reset button; gamma 0.5 to 3.0; quality 1 to 100). Budget: a drag frame within 8 ms (Platen's WP-PLT-4 budget).

## 8. Icon buttons, canvas glyphs and the toolbar (WP-UIK-22)

```rust
impl<Msg> Button<Msg> {
	pub fn icon(self, icon: RibbonIcon) -> Self;   // a 16 px glyph before the label
	pub fn icon_only(self, icon: RibbonIcon) -> Self; // a square 28 px button; the label is its name and tooltip
	pub fn toggled(self, on: Option<bool>) -> Self; // a toggle button (pressed state); None for a plain one
	pub fn on_hold(self, start: Msg, end: Msg) -> Self; // start on press (pointer or Space), end on release, leave or focus loss
}
impl<Msg> Shortcuts<Msg> {
	pub fn bind_hold(self, shortcut: Shortcut, start: Msg, end: Msg) -> Self; // a held shortcut (Platen's `\` for Before)
}
pub fn segmented_icons<Msg: 'static>(
	label: UiText, options: impl IntoIterator<Item = (RibbonIcon, UiText)>, selected: usize,
	on_select: impl Fn(usize) -> Msg + 'static,
) -> Element<Msg>;
pub fn toolbar<Msg: 'static>(label: UiText, groups: Vec<Vec<Element<Msg>>>) -> Element<Msg>;
```

- **Glyphs** added to the ribbon set, each with an SVG master in `assets/icons/` in the house stroke style: ZoomIn, ZoomOut, ZoomFit, ZoomSelection, RotateLeft, RotateRight, Add, Duplicate, Remove, Detect, Refresh, Portrait, Landscape, Reset, Tick. Rotate left and right and Portrait and Landscape never mirror (they describe a turn and a shape, not a direction).
- **Toolbar.** One row, a hairline between groups, one Tab stop: Tab lands on the last focused control (else the first) and the next Tab leaves the toolbar; Left and Right (swapped in right to left), Home and End move among the enabled controls. A `Toolbar` node named by `label`. It holds any controls (buttons, a segmented control, a dropdown); a control that uses Left and Right itself (a segmented control) keeps them, and the toolbar moves on at its ends.
- **Hold.** A button with `on_hold` sends `start` when pressed by the pointer or Space and `end` when released, when the pointer leaves while pressed, or when it loses the focus; it shows its pressed state meanwhile (Platen's "Before", held to compare). Key releases need nothing new: core already delivers a release as `WidgetEvent::Key` with `pressed: false`, bubbling from the focused widget like a press, and the shell passes winit's released state through (read from `runtime.rs` and the shell's `app.rs`, not run). Auto-repeated presses (`repeat: true`) are ignored, so `start` is sent once. Enter does not hold; it clicks.
- **Held shortcut.** `Shortcuts::bind_hold` makes `ShortcutHost` send `start` on the first press of the shortcut that the focused chain left alone and `end` on that key's release, whatever modifiers are held by then; repeats are ignored. A text field that types the character consumes the press, so no hold starts there.
- **The window losing the focus.** Today core clears its pressed pointer without telling the widget and the shell drops winit's synthetic releases, so a hold could stick after Alt+Tab. WP-UIK-29 makes core deliver those releases (section 12); `on_hold` and `bind_hold` then end without any change of their own, and WP-UIK-29's tests cover both.
- Tooltips come from `tooltip` as today; an icon-only button's tooltip is its name, shortcut and disabled reason.

**Tests.** Icon buttons in every variant and state; a toggled button's pressed state in the tree; the toolbar's Tab and arrow behaviour, with a segmented control inside; `on_hold` by pointer (release, leave) and by Space (release, repeats ignored, focus moved away); `bind_hold` start and end, and no hold while a text field has the focus; glyph goldens at 16 px in each theme. Goldens: `widgets/button-icon-*`, `widgets/segmented-icons-*`, `widgets/toolbar-*` (LTR and ar-XB). Gallery: the Canvas page, the toolbar section (Platen's tool strip shape: View, Detect, Selections, Rotate, Zoom). Budget: binary growth under 40 KB.

## 9. Two-axis scrolling (WP-UIK-26)

```rust
pub enum ScrollAxis { Vertical, Horizontal, Both }
pub fn scroll_view_axis<Msg: 'static>(label: UiText, axis: ScrollAxis, child: Element<Msg>) -> Element<Msg>;
// core: ScrollState gains `offset_x`; ScrollInfo gains `viewport_width` and `content_width`;
// Widget::scrolls() stays (vertical); Widget::scroll_axis() -> ScrollAxis is new, default Vertical;
// EventCx::scroll_by_x(delta) beside scroll_by.
```

- `scroll_view` keeps its signature and behaviour (vertical), so no golden changes. On a horizontal or two-axis view: Shift+wheel and a horizontal wheel delta scroll sideways, Left and Right scroll when nothing inside uses them, a thumb along the bottom edge is draggable, and the start of the content is at the start side (right to left starts scrolled to the right edge).
- Keeping a focused child in view applies on both axes.

**Tests.** Core unit tests for the two offsets, clamping and keeping a focused child visible; widget tests for the wheel with and without Shift, keys, thumb drags, right-to-left start. Goldens: `widgets/scroll-horizontal-*` and `-both-*` (LTR, ar-XB); every existing scroll golden unchanged. Gallery: the Layout page, a wide row of cards in a horizontal view. Budget: a wheel step within 8 ms over a strip of 200 tiles.

## 10. App catalogue hook and text adapter (WP-UIK-27)

- **Catalogue.** `lintel-i18n` gains a `build` feature with `lintel_i18n::build::compile_app(messages_dir, out_dir)`: an app's `build.rs` compiles its own `messages/<locale>/*.toml` (or `messages/<locale>.toml`) into `msg::` constants and an embedded table, with en-XA and ar-XB generated, by the same code Lintel's own build script uses (moved, not copied). At start the app calls `lintel_i18n::register(app_catalogue())`; `t()` looks keys up in the app's table and then Lintel's. Keys keep the app's prefix (`platen.*`), and a duplicate of a Lintel key is a build error.
- **Check.** `lintel_i18n::check::check_app(root)` is the library form of `cargo xtask check-i18n` (literals in `UiText::data`, pseudo-locale drift, unused keys), so an app's own test can run it.
- **Text adapter.** `lintel_text::shell::ShellText`: the `TextMeasure` adapter that measures and draws glyph runs with the bundled fonts, moved out of the harness (`SharedText`) and the gallery (`ShellText`, UIK-186), which both use it instead.

**Tests.** A fixture app catalogue in `crates/lintel-i18n/tests/` compiled by the build function: keys resolve, pseudo-locales generate, a duplicate key fails, `check_app` finds a planted literal. The gallery and harness goldens are unchanged after the adapter moves. Budget: no new dependency.

## 11. Tile grid and strip (WP-UIK-28)

```rust
pub struct Tile { pub id: ItemId, pub picture: Option<Image>, pub caption: UiText, pub detail: Option<UiText>,
	pub checked: Option<bool>, pub badge: Option<UiText>, pub name: UiText, pub description: Option<UiText> }
pub enum TileAction { Rotate, Remove }    // drawn on hover and focus as small icon buttons on the tile
pub enum TileLayout { Wrap { min_width: f32 }, Strip { height: f32 } }

pub struct TileGrid<Msg>;
impl<Msg> TileGrid<Msg> {
	pub fn new(label: UiText, layout: TileLayout, tiles: Vec<Tile>) -> Self;
	pub fn selection(self, selection: &Selection) -> Self; // the list's Selection: single or multi
	pub fn actions(self, actions: &[TileAction]) -> Self;
	pub fn reorderable(self, on: bool) -> Self;
	pub fn empty_text(self, text: UiText) -> Self;
	pub fn on_change(self, f: impl Fn(Selection) -> Msg + 'static) -> Self;
	pub fn on_activate(self, f: impl Fn(ItemId) -> Msg + 'static) -> Self;   // Enter, double-click
	pub fn on_toggle(self, f: impl Fn(ItemId, bool) -> Msg + 'static) -> Self; // Space, the tick
	pub fn on_action(self, f: impl Fn(ItemId, TileAction) -> Msg + 'static) -> Self;
	pub fn on_move(self, f: impl Fn(ItemId, usize) -> Msg + 'static) -> Self; // Ctrl+arrows, drag
}
```

- One widget that draws, scrolls and describes all its tiles (like `List`), one Tab stop. Arrows move in two dimensions (in the strip, Left and Right only; swapped in right to left), Home and End, Page keys by a screen; Space ticks; Enter activates; Delete sends `Remove` when that action is offered; Ctrl+arrows move the tile when reorderable. The picture is drawn contained and smooth on `surface.deep`, never tinted; the caption and detail under it; the tick and badge at the top start corner; the action buttons at the top end. Hover and focus show the actions; the highlighted tile has the 2 px focus ring.
- The strip sits in a horizontal scroll (WP-UIK-26) and keeps the highlighted tile in view; the wrap layout sizes columns like `wrap_grid` and scrolls in the surrounding view.
- **Accessibility.** `ListBox` named by `label`, `ListBoxOption` per tile with name, description, position, set size, selected and toggled; the actions as part nodes named "Rotate {name}" and "Remove {name}"; the active descendant is the highlighted tile.

**Tests.** Keys in both layouts and directions, reorder by keys and drag, toggles, actions by pointer and by key, empty text, the tree. Goldens (`widgets/tile_grid-*`): none, one, five tiles in wrap; a strip with an overflow; hover with actions; ar-XB; en-XA. Gallery: the Canvas page, the tile section under the image viewer, its tiles cut from the same test picture. Budget: a key step within 8 ms over 200 tiles with pictures.

## 12. Held input across focus loss, and frame stamps (WP-UIK-29)

Two small additions to core, the shell's frame records, the drive interface and the test adapter, for Platen's hold-to-compare (G20) and its latency gate (G22) (UIK-292, UIK-294).

### Releases when the window loses the focus

- Core keeps the set of keys it has delivered a press for and not yet a release (by `Key`, at most a handful). On `Event::WindowFocused(false)` it delivers, before anything else, a `WidgetEvent::Key` with `pressed: false` for each, bubbling from the focused widget as a real release does, and a `WidgetEvent::PointerUp` (at the last pointer position, the held button) to the widget holding the pressed pointer, in place of clearing `pressed` silently. No `Click` follows. The set empties.
- The shell keeps dropping winit's synthetic key events (UIK-137): core's releases cover every platform, including Wayland, where winit sends none (winit's documentation, not tried), and the harness.
- Widgets that end a drag on `PointerUp` (scroll thumbs, the slider, the viewer) now end it when the window loses the focus, which is the right outcome; no golden shows a mid-drag frame after a focus loss.

### Frame stamps

```rust
pub trait App {
	/// A number the app chooses for the state its next view shows (Platen: a counter it bumps when
	/// an adjusted tile lands). Recorded with each painted frame; 0 by default.
	fn frame_stamp(&self) -> u64 { 0 }
}

// lintel-shell: Host::frame_stamp(&self) -> u64, default 0, implemented for Runtime<A> as app().frame_stamp(),
// read right after Host::frame(), so it is the stamp of the model that view was built from.

// lintel-drive::log
pub struct FrameRecord { /* as today */ pub stamp: u64, pub t_us: u64 } // t_us: when the frame was presented, on the log's clock
pub fn now_us() -> u64;                                   // the same clock, for an in-process test to stamp its input
pub fn frames_since(frame: u64) -> Vec<FrameRecord>;      // the kept records after `frame`, oldest first

// protocol: a wait_for condition
Condition::StampAtLeast { stamp_at_least: u64 }           // the reply carries the first FrameRecord with stamp >= n
```

- **Where frames are recorded.** The windowed shell after presenting (`t_us` after the present call returns) and the headless runner after its frame, as today with the stamp added; and the test adapter (`lintel-test/src/drive.rs`), which records a frame on each idle paint. With `HarnessBuilder::render_frames(true)` the harness also renders each idle paint with the CPU backend in fast mode before recording, so a latency read from the harness includes rasterising; it is off by default, so no test slows down.
- **How Platen gates latency.** Its test takes `log::now_us()` and the stamp it expects when it sends a value-changing message, then `wait_for` `stamp_at_least` (or `frames_since`) gives the frame and its `t_us`; the difference is input to pixels on screen. The drive feature carries the log, so the gate runs in the drive-enabled test build, as the drive tests already do.
- Without the drive feature nothing is recorded and `frame_stamp` is never called. `LINTEL_FRAME_STATS=1` is unchanged.

**Tests.** Core unit tests: a key held across `WindowFocused(false)` reaches the focused widget's ancestors as a release; a pressed pointer gets `PointerUp` and no `Click`; nothing is sent when nothing is held. In `crates/lintel-test/tests/held_input.rs`: a `Button::on_hold` held by Space and by the pointer ends on window focus loss; a `bind_hold` shortcut ends likewise. In `crates/lintel-test/tests/frame_stamps.rs`: an app whose stamp follows a counter; `wait_for` `stamp_at_least` returns the first frame with it, on the test adapter and on the headless runner; `t_us` is monotonic; `render_frames(true)` makes each idle paint cost a render. No golden changes. **Budget:** `make budget` unchanged within noise; recording a frame adds under 5 µs.

## Order: waves and the stack

At most **two** builders run at once on this plan (UIK-271; Lintel's general rule allows three). Packages in a wave own disjoint files. Core, shell and scene changes come first and separately from the widgets that use them. Each package is one branch and one layer of a stack of pull requests on `liminal-hq-labs/lintel`, bottom to top in the order below, which is also the order they are merged into local `main` (UIK-262).

| Layer | Package | Branch | Wave | Stack parent | Unblocks in Platen |
| --- | --- | --- | --- | --- | --- |
| 1 | WP-UIK-18 Core input: click count, pointer position, cursors, label wrapping | `feat/core-input` | 1 | `main` | P0 (wrapping); P2 polish |
| 2 | WP-UIK-19 Marquee model and the widget scaffold | `feat/marquee-model` | 1 | `feat/core-input` | P2 (with 20) |
| 3 | WP-UIK-20 Image viewer and marquee layer | `feat/image-view` | 2 | `feat/marquee-model` | **P2** (WP-PLT-6, WP-PLT-7 swap), P5, P6 |
| 4 | WP-UIK-21 Live images | `feat/live-images` | 2 | `feat/image-view` | P2 at high resolution, P6 |
| 5 | WP-UIK-22 Icon buttons, canvas glyphs and the toolbar | `feat/icon-buttons` | 3 | `feat/live-images` | P2 (tool strip), P1 (rotate and orientation switches) |
| 6 | WP-UIK-23 Text field hints and errors, number field | `feat/number-field` | 3 | `feat/icon-buttons` | **P1** (WP-PLT-4's `NumberField`), P4 |
| 7 | WP-UIK-24 Collapsible section and split pane | `feat/section-split` | 4 | `feat/number-field` | **P1** (`Section`), P0 polish (resizable column) |
| 8 | WP-UIK-25 Slider | `feat/slider` | 4 | `feat/section-split` | P1, **P6** |
| 9 | WP-UIK-26 Two-axis scrolling | `feat/two-axis-scroll` | 5 | `feat/slider` | P2 (strip), narrow windows |
| 10 | WP-UIK-27 App catalogue hook and text adapter | `feat/app-catalogue` | 5 | `feat/two-axis-scroll` | P0 (drops two copied files) |
| 11 | WP-UIK-28 Tile grid and strip | `feat/tile-grid` | 6 | `feat/app-catalogue` | P2 (Items view, WP-PLT-8), **P7** (page strip) |
| 12 | WP-UIK-29 Held input across focus loss, and frame stamps | `feat/held-input-stamps` | 6 | `feat/tile-grid` | P6 polish (a hold never sticks), **P6's latency gate** |

Real dependencies (what must be merged before a builder starts): 20 needs 18 and 19; 22, 23 need 19 (the scaffold); 24 and 25 need 18 and 19, and 25 needs 23 (its partner field); 26 needs nothing new; 27 needs nothing; 28 needs 22 and 26; 29 needs 22 (its tests hold a button and a shortcut) and 26 (both edit `runtime.rs`), and 25 needs 22 too, for the reset glyph in its gallery row. The stack's linear order is the merge order, not a dependency chain: layer 4 (scene and renderer) sits above two widget layers only because it runs beside the viewer and nothing below it depends on it.

The image viewer is first because Platen's P2 is its costliest fallback (about 1,200 lines of app-local canvas). Platen's P1 widgets have app-local fallbacks (WP-PLT-4) that are cheap, so they follow; WP-PLT-4 is skipped for any widget Lintel has shipped by the time it starts.

## Shared files and who edits them

| File | Rule |
| --- | --- |
| `crates/lintel-widgets/src/lib.rs` | WP-UIK-19 registers every planned module once (`image_view`, `marquee`, `number_field`, `section`, `slider`, `split`, `tile_grid`, `toolbar`) as stubs with a one-line doc comment, as the scaffold did for the first widgets. No later package edits it |
| `apps/gallery/src/pages.rs`, `app.rs`, `view/mod.rs` and the page files | WP-UIK-19 adds the Canvas, Inputs and Layout pages, one section file per widget (`view/canvas/{toolbar,image_view,tile_grid}.rs`, `view/inputs/{number_field,slider}.rs`, `view/layout/{section_split,scroll}.rs`) returning an empty column, one model field and one message variant per section wired to the section's own `update`, the pages' tests, and re-records every gallery golden once (the sidebar gains three rows). Later packages edit only their own section file and their page's goldens. Two packages in one wave never share a page |
| `messages/en-CA.toml` | WP-UIK-19 adds one marker comment block per widget (`# --- image_view ---` and so on, each two lines). A package adds its keys only under its own marker |
| `SPEC.md` | Each package rewrites only its own bullet under "Platen's additions" |
| `docs/decisions.md`, `docs/progress.md` | Each package adds its own rows (next free `UIK-n`; the orchestrator renumbers on merge if two collide) and one progress entry |
| `crates/lintel-core/src/{widget,runtime,tree,state}.rs` | WP-UIK-18, WP-UIK-26 and WP-UIK-29 (`runtime.rs` and `app.rs` only), each in a different wave |
| `crates/lintel-test/src/harness.rs` | WP-UIK-18, then WP-UIK-29 (`HarnessBuilder::render_frames` only); other packages put helpers in their own test files |
| `crates/lintel-shell/src/{app,child,headless}.rs` | WP-UIK-18 (the cursor), then WP-UIK-29 (the frame stamp at the existing `record_frame` sites) |

## Pull requests and the stack

Owner instruction (UIK-262): everything this plan adds to Lintel is also shaped as stacked pull requests on `liminal-hq-labs/lintel`, managed with `gh stack`, and local work never waits on them. Platen builds against Lintel's local `main`.

- **One package, one branch, one layer.** Named `<type>/<topic>` as in the table. A builder works in `~/source/worktrees/lintel/<topic>` on a branch made from local `main` once the packages it depends on are merged there. Its commits are clean for review: one logical commit per concern (a core change, its tests, the gallery section, the docs), no work-in-progress or fix-up commits; Conventional Commits with the trailer.
- **PR text.** The builder writes `~/Documents/Liminal HQ/Rust UI toolkit/<package>/PR.md` by Lintel's rules: a title (capitalized, imperative, about 70 characters, no prefix), `## Summary` with flat bullets that open with a **bold lead-in**, `## Test plan` with `- [x]` or `- [ ]` items naming the commands run, and what was not verified. It also names the stack parent.
- **Keeping `main` and the stack the same.** When a package passes its gates, the orchestrator rebases its branch onto the top of the stack (the previous layer's branch), resolves the shared-doc conflicts there once, runs `make validate`, and merges it into local `main` with a merge commit. After every merge `git diff main <top layer>` is empty: that is the invariant to check. Rebasing an unmerged topic branch is allowed; the merge into `main` is never a squash or a rebase merge. The layer branches stay until their pull requests are merged on GitHub or abandoned, then are deleted with their worktrees.
- **Opening the pull requests.** The repository and its `origin` remote exist (owner's go, 2026-12-12). After merging a layer locally, the orchestrator adds it to the stack and opens or updates its pull request against `main`; builders never push.

### Publishing checklist (the orchestrator's)

- [x] Create `liminal-hq-labs/lintel` on GitHub (merge commits only, branches deleted on merge) and add `origin`; push `main`.
- [ ] For the first layer: `gh stack init feat/core-input` (or `gh stack init` on that branch), then `gh stack submit` with the PR text from its `PR.md`.
- [ ] For each later layer, in table order: check out the previous layer, `gh stack add <branch>`, confirm `git diff main <branch>` is empty after the local merge, then `gh stack submit` (or `gh stack push`) and paste its `PR.md`.
- [ ] After a layer merges on GitHub: `gh stack sync`, delete the merged branch locally and its worktree (`git worktree remove`, `git worktree prune`), and pull `main` (it already holds the change, so the pull is a merge of an identical tree).
- [ ] If the stack needs reshaping (a package abandoned): `gh stack modify`, then re-check the invariant.

The `gh stack` subcommands are as its `--help` lists them; none was run for this plan.

## How Platen consumes this

Each swap is one small change in Platen, done when the Lintel package is merged into local `main`. The app-local names are those of Platen's `docs/lintel-gaps.md` and `docs/work-packages.md`.

| Platen today (fallback) | Swap to | What the Platen change does |
| --- | --- | --- |
| `apps/platen/src/preview/canvas.rs` `PreviewCanvas` (paint and input), `preview/handles.rs`, `preview/keys.rs` | `lintel_widgets::image_view::ImageView` | Delete the three files; `view/preview.rs` builds `ImageView::new(t(platen.preview.canvas), glass_mm).picture(raster, glass_rect).pixels_per_unit(dpi / 25.4).rows_ready(..).scan_line(previewing).view(model.view).marquees(..).active(..).rules(..).nudge_steps(1.0, 10.0, device_step).dim_outside(Some(0.35)).show_marquees(!previewing)`, and `update` handles `MarqueeEvent` by writing to its `Selection`s |
| `preview/transform.rs` | `image_view::{View, Zoom, Transform}` | Keep only the toolstrip's zoom list; zoom buttons call `View::step` and `View::fit_rect` |
| `preview/selections.rs` geometry | `marquee::{MarqueeRect, MarqueeRules, constrain}` | `platen-core`'s `Selection` (mm, angle) converts to `MarqueeRect` one to one; the tick is `checked`, the output rotation is `turn`, the number is `chip` |
| The canvas's own click timing | `EventCx::click_count` (inside the viewer) | Nothing left to do in the app: double-click arrives as `MarqueeEvent::Open` |
| Large handles as the only affordance | Cursors from the viewer | Nothing to do |
| Per-selection adjusted preview (P6) | `ImageView::overlays` | Each adjusted crop becomes `RegionOverlay { image, place: selection_rect, clip: Some(id) }` |
| Preview capped at about 1 megapixel, rebuilt each update | `LiveImage` | The preview raster becomes one `LiveImage`; each batch of rows is `write_rows`; the view passes `live.image()`. The cap in PLT-9 can rise |
| `apps/platen/src/widgets/number_field.rs` `NumberField` | `lintel_widgets::number_field::NumberField` | Same builder names (`range`, `step`, `unit`, `on_commit`); delete the file |
| A muted label under a field, placed by the app | `TextField::hint`, `TextField::error` | Replace the extra label |
| `widgets/section.rs` `Section` | `lintel_widgets::section::section` | Same arguments (`open`, `on_toggle`, a trailing switch for "Show in preview") |
| `widgets/slider.rs` `Slider` with a field beside it | `slider::Slider` and `slider_with_field` | Delete the file; J2's double-click reset is `reset_to(0.0)` |
| Section headings with the selection chip and folded summaries | `section(..).leading(chip).summary(text)` | — |
| "Before" held to compare | `Button::on_hold(BeforeOn, BeforeOff)` and leaving that selection's overlay out | — |
| `\` toggles "Before" (the fallback) | `Shortcuts::bind_hold(backslash, BeforeOn, BeforeOff)` | The key holds instead of toggling |
| One small image per selection through `image_with`, a new `Image` per result | `RegionOverlay` per selection in `ImageView::overlays`, each backed by one `LiveImage` per selection (`write_rect` or a whole write, `resize` when the box changes); the draft and the full result are two overlays, the full one fading in by `opacity` | The tile cache keeps `LiveImage`s; nothing allocates per result in steady state |
| App-local slider with its own drag and commit, reset glyph and Auto mark | `Slider::on_change`, `on_commit`, `reset_to`, `marker`, `label_inline(96.0)`, and `slider_with_field(.., Some(reset_button))` | J2 to J5's one-row form needs no app-side measuring |
| Messages stamped with `Instant::now()` and read by the test | `App::frame_stamp` and `wait_for` `stamp_at_least` (or `log::frames_since`) | WP-PLT-16's latency test reads painted-frame times from Lintel |
| `LevelsStrip` (app-local) | Stays app-local | — |
| Fixed 340 px settings column | `split::split(..).limits(300.0, 460.0, 360.0)` | The column's width moves into the model and persists |
| Tool strip of plain buttons, rotate and orientation as text segments | `Button::icon_only`, `segmented_icons`, `toolbar` | One Tab stop for the strip, as `ui.md` asks |
| `widgets/tile.rs` and `preview/items.rs` tiles in a `Grid` | `tile_grid::TileGrid` with `TileLayout::Wrap` (Items view) and `TileLayout::Strip` (P7's page strip) | Delete `tile.rs`; `items.rs` maps selections to `Tile`s |
| Thumbnail strip wrapping into a vertical grid | `scroll_view_axis(.., ScrollAxis::Horizontal, ..)` or the tile strip | — |
| `apps/platen/src/text.rs` (marked copy) | `lintel_text::shell::ShellText` | Delete the file |
| `build.rs` with a marked copy of Lintel's catalogue code; strings as `UiText::data` | `lintel_i18n::build::compile_app` and `lintel_i18n::register` | `build.rs` shrinks to one call; strings become `t(msg::PLATEN_…)` |
| Long hints given an explicit width | `Label::wrap(true)` | Drop the widths |
| Combo box for resolution (G12) | Stays: dropdown with "Custom…" and a `NumberField` | — |
| Drag a file out (G14) | Stays: "Open folder" and "Copy path" | — |

Platen's goldens that show these widgets change at each swap; that is expected and is part of the swap's change.

## Not verified

This plan was written from reading Lintel's code and docs at `a845d99`, not from running anything; the G18 to G22 additions from reading it at `30fda15`, likewise not run. In particular: that taffy asks a leaf for its min-content width in the cases UIK-189 describes (read from `tree.rs`'s measure function, not traced); that winit sets the cursor shapes listed on every platform Lintel supports; that vello 0.12 has no partial texture upload; that AccessKit's `ListBoxOption` inside a `Group` reads well in Orca; the binary-size headroom under the 13 MiB CPU-only ceiling (the last recorded size is 12.09 MiB, before later packages); that core delivers key releases end to end from a real keyboard on Wayland, X11 and Windows (read from `runtime.rs`'s `key` and the shell's `translate_key` call, not pressed); that winit sends no synthetic releases on Wayland; that a slider leaf can choose its form in its measure function as a wrapping label will (UIK-264 is itself not built); that the spare-buffer scheme reaches zero allocations once the display list holding the last snapshot is dropped each frame (it depends on the runtime and the drive log not keeping older lists); and the cross-product claims for Folio, which come from its source tree's file names (a spread canvas with rotation, slider rows), not from a plan to port it.

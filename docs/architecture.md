# Architecture

## Crates and the dependency rule

```text
lintel-tokens   lintel-i18n   lintel-scene
        \            |            |
         +--------- lintel-core --+------ lintel-text (implements core's TextMeasure)
                       |
                lintel-widgets            lintel-render (scene -> cpu | gpu)
                       |                        |
                  lintel-test  <----------------+          lintel-shell (winit, OS)
                                                                 |
                                                         apps/gallery
                                                (the harness, as a dev-dependency only)
```

- `lintel-tokens`, `lintel-i18n`, `lintel-scene`, `lintel-text` and `lintel-core` have no platform dependency: no winit, wgpu, softbuffer or OS crate.
- Only `lintel-shell` touches the OS window. It hands `lintel-render` a raw window handle for presenting.
- `lintel-render`'s `gpu` feature (on by default) pulls in wgpu and vello. `--no-default-features` gives a CPU-only build. `lintel-shell` and the gallery pass the feature through.
- `lintel-test` depends on everything except `lintel-shell`, so every widget test runs headless.

## App model

Elm style: an app implements `update(&mut self, Msg) -> Task<Msg>` and `view(&self) -> Element<Msg>`. The view is rebuilt after each message. Widget state (focus, caret, scroll, open menus) is kept in core, keyed by path and an optional `.key()`. `Proxy<Msg>` is a cloneable sender any thread can post through, over winit's `EventLoopProxy`. Small trees make a full rebuild cheap.

## Async tasks

`lintel-core/src/exec/` holds Lintel's own executor, written on `std` alone with `futures-core` for `Stream` (UIK-412). Each `Runtime` owns an `Exec`: a slab of futures and streams, a ready queue that per-task wakers feed (each waker also calls the shell's wake function, so nothing new reaches winit), the keys of replaceable tasks and a scope that aborts everything when the window closes. `Runtime::pump` polls each woken task once, takes the inbox, runs `update` for everything queued and repeats, giving the thread back after 4 ms (UIK-413). Blocking work goes to a `Pool` (a priority queue in front of threads started as needed), and a job's messages come back through the same inbox as proxy messages, tagged with their task so an aborted task's messages are dropped where they are taken in and again where they are run (UIK-418).

Idle accounting (UIK-422): the tracker of a runtime counts `Busy` guards and the sources linked to it (a channel counts producers' guards and an item waiting for a parked job). A job blocked in `Receiver::recv_blocking` lowers the count while it waits. `Runtime::activity` and `wait_for_activity` expose a condition variable, which is how the harness waits without sleeping.

The executor is not generic over the message type (bodies are erased and the keys, scope, pool and queues are shared code), which keeps the three runtimes of the gallery from tripling its size (UIK-428). Never block inside a future: a poll that holds the UI thread misses frames, and in a debug build a poll over 2 ms writes the task's label to standard error. Do not call `pollster::block_on` inside a task; `lintel-render` blocks on wgpu's set-up once, before the loop.

## Layout

Taffy behind core's own `Row`, `Column`, `Stack`, `Grid`, `Scroll` and `Spacer`. Padding and gap take token names, not pixels. Right-to-left mirrors `Row` and alignment.

## Rendering

One display list (`lintel-scene`, on kurbo and peniko), two backends behind the `Backend` trait.

- **CPU** (`cpu`): vello_cpu, presented through softbuffer. On screen it may use the fast u8 pipeline. Goldens always use the f32 pipeline, single-threaded, at the baseline SIMD level.
- **GPU** (`gpu`): vello on wgpu, rendered to a texture and blitted to the window surface. Linux tries Vulkan then GL; Windows tries DX12, Vulkan then GL. vello needs compute shaders, so a GL-only adapter fails set-up and `auto` falls to the CPU.
- **Shared:** shadows are nine-slice images, blurred once per theme load on the CPU and drawn as images by both backends. Glyph outlines come from the same bundled fonts on both paths.

### Pictures

`DisplayList::image` and `image_with` carry an RGBA8 `Image` (premultiplied, shared by `Arc`) and an `ImageFilter`. A widget reaches them through `PaintCx::image` and `image_with`, or the `Picture` widget. Before drawing, each backend asks `ImageFilter::resample_size` how large the picture will be in device pixels; a smooth picture drawn smaller than itself is averaged down to that size (`Image::downscaled`, integer arithmetic, one implementation in `lintel-scene` that both backends call) and cached by source bytes and size, then drawn 1:1 with bilinear sampling; a nearest picture is sampled as it is. So the CPU goldens are byte for byte stable and the GPU frame follows within the parity metric (UIK-231). Nothing here decodes a file: an app brings decoded pixels (`Image::from_rgba8`).

A picture that changes a band at a time is a `LiveImage` (`lintel-scene`, `live.rs`), and `LiveImage::image()` gives an `Image` that carries a `LiveTag`: the live image's id, its generation and the row bands the last 32 generations changed. Plain images are cached by the address of their bytes, so a picture replaced every frame added an entry a frame; a live image's entry is keyed by its id (and its drawn size when it is smaller than itself) and updated in place. The CPU backend prepares only the output rows the changed bands reach, a 1:1 copy or `Image::downscaled_rows`, which runs the code `downscaled` runs, so a band update is byte for byte a full prepare; if the entry is more than 32 generations behind or the size changed it prepares the whole image. The GPU backend replaces its entry with a whole upload: vello 0.12's image API takes an `ImageData` blob that its atlas writes in full (a new generation is a new blob), and the one other route, `Renderer::override_image` with a `wgpu::Texture`, needs a device and a texture the translator does not own. Both backends also drop an entry not drawn in the last 120 renders before the 256-entry limit clears everything (UIK-268, UIK-291, UIK-305 to UIK-307).

### Choosing a backend

`auto` is the default:

1. Request a wgpu adapter with `PowerPreference::LowPower`.
2. Reject it if there is none, if its device type is `Cpu` (lavapipe, llvmpipe, WARP), or if vello's set-up fails.
3. On any rejection, use the CPU backend and log one line saying why.

If the GPU device is lost at run time, Lintel switches to the CPU backend, redraws and logs it. `LINTEL_RENDERER=auto|gpu|cpu` or `--renderer` overrides the choice, and `gpu` accepts a software adapter. wgpu's `WGPU_BACKEND` and `WGPU_ADAPTER_NAME` are honoured. Pick the adapter in our own code: a name that matches nothing is "no usable GPU", never a panic. The chosen backend and adapter go in the log and are available to an app's About dialog.

## Popups and windows

Menus, dropdowns, tooltips and toasts draw inside the window, clipped to it, where the shell shows no popups (tests, goldens, the web). Menus are popup surfaces of their own, which can reach beyond the window, where it does (UIK-210 to UIK-214, [popups.md](popups.md)). Dialogs are child windows: parented, centred and modal by disabling the parent.

## The shell seam

`lintel-shell` has cross-platform modules (`app`, `window`, `proxy`, `clipboard`, `ime`, `child`) over the `Platform` trait. `src/linux/**` and `src/windows/**` implement it and are compiled only on their own operating system, so two builders can work on them at once.

## Window icon

`WindowConfig::icon` is applied by `Shell::open` for every window, main and child, before the platform hook runs, through winit's `with_window_icon` (X11 and Windows). Wayland has no per-window icon, so the compositor reads the desktop file named by `WindowConfig::app_id` (UIK-234).

## Focus regions

Core, not a widget, handles F6: `Element::region` marks a node, `Runtime` lists the regions in tree order with the widget each would focus, steps through them and remembers the last focus per region name (`crates/lintel-core/src/region.rs`, UIK-235). `Command::FocusRegion` never leaves core.

## Icons

16 px stroke paths ported from the chrome's `icons.tsx` (viewBox 16, 1.25 stroke, round caps). Their SVG masters live in `assets/icons/`; everything raster is rendered down from an SVG master by script.

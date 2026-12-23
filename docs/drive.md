# The drive interface

A way for an agent or a test to look at a Lintel app and use it: a widget tree, a query language with built-in checks, typed batches, screenshots, input, waiting and logs. It runs inside the app, only when asked for, only on this machine, and can run with no window at all. The plan it follows is `~/Documents/Liminal HQ/Remix builder/lintel-plans/DRIVE-INTERFACE.md`; decisions are UIK-243 to UIK-251. The agent-facing server is `lintel-mcp` (`docs/drive-mcp.md`).

There is **no eval**. A native app has no script engine to borrow, and running arbitrary code inside it breaks its encapsulation. An agent gets four things instead: a semantic tree, a declarative query with assertions, a batch of typed steps, and (later, WP-UIK-D9) actions an app chooses to register.

## What is built

| Part | Where | State |
| --- | --- | --- |
| Protocol, tree snapshot, selectors, query and checks, batches, screenshots, rings, dispatcher, server | `crates/lintel-drive` | Built (WP-UIK-D1, D8) |
| `Runtime::is_settled`, `pending_len`; `Host` seams | `crates/lintel-core/src/runtime.rs`, `crates/lintel-shell/src/child.rs` | Built (WP-UIK-D2) |
| `DriveTarget` for `Harness`, `Harness::drive` | `crates/lintel-test/src/drive.rs` | Built (the adapter half of WP-UIK-D3; no recorded scripts yet) |
| In-process server in the shell | `crates/lintel-shell/src/drive.rs` and `app.rs`, feature `drive` | Built (WP-UIK-D4) |
| Headless runner | `crates/lintel-shell/src/headless.rs` | Built (WP-UIK-D5) |
| App-registered actions (`DriveActions`, `Schema`, `actions` and `call`, `ShellOptions::drive`, `Harness::with_actions`) | `crates/lintel-drive/src/{actions,schema}.rs` | Built (WP-UIK-D9) |
| The MCP server `lintel-mcp` | `crates/lintel-mcp`, `docs/drive-mcp.md` | Built (WP-UIK-D6) |
| CI jobs | | Not built (WP-UIK-D7) |

## Turning it on

The code is compiled only with the `drive` feature (`lintel-shell/drive`; the gallery forwards it as `lintel-gallery/drive`). No default or release build has it, and `cargo xtask size` fails when a release binary holds the interface's strings; `cargo xtask size --drive` adds a control build that must hold them and reports the cost.

With the feature compiled in, nothing starts unless `LINTEL_DRIVE=1`. Without it there is no thread and no socket, only one environment read. When it starts, the process prints one line to standard error (`lintel-drive: listening on unix:…, pid …`), and a driven window's title gets "— driven" after it (not in headless mode).

```sh
cargo build -p lintel-gallery --features drive
LINTEL_DRIVE=1 LINTEL_HEADLESS=1 target/debug/lintel-gallery --page forms
```

## Headless: `LINTEL_HEADLESS=1`

The headless runner runs any app with no connection to a display. It drives the same `Host`s as the winit loop, with a channel where winit's event loop proxy is: the real clock, real background tasks and proxies, child windows as further virtual windows, an in-memory clipboard, quit on `Quit` or when the main window closes. The loop blocks while nothing wants a frame (no wake-ups) and ticks at 60 Hz while an animation does. `LINTEL_HEADLESS_SCALE` (0.5 to 4, default 1) sets the scale; the window's size is `WindowConfig::size`.

It does not draw anything except on request (a screenshot, or the frame an animation asks for). Popups are not supported there, so menus, tooltips and dropdowns draw inside the window, as in the goldens.

## Driving a real window

The winit path is exercised under `xvfb-run` by `crates/lintel-mcp/tests/gallery.rs` (a real window on a private X server with no window manager). If an app is already running on a display the owner started, with `LINTEL_DRIVE=1`, it can be driven. Input goes in at Lintel's event boundary (`Host::handle_event` in logical pixels, and AccessKit actions), never to X11, Wayland or Win32, so it does not move the owner's pointer or focus. Never start a window on the owner's desktop to drive it: use `LINTEL_HEADLESS=1`, or `xvfb-run` with `WAYLAND_DISPLAY` unset and `XDG_SESSION_TYPE=x11`. A real window's size and scale are the window manager's, so `set` refuses them there.

## Where it listens

- **Linux and macOS:** a Unix domain socket `<pid>.sock` in `$XDG_RUNTIME_DIR/lintel-drive/` (mode 0700; the socket is 0600). A session folder whose socket path would be over the system's limit (about 100 bytes) gets the socket in `lintel-drive-<pid>/` under the temporary folder instead, also 0700.
- **Windows:** TCP on `127.0.0.1`, a free port, never another address. Each accepted peer must be a loopback address.
- **The session file** `<pid>.json` in the same folder (0600) names the endpoint and holds the token: `{"protocol":"lintel-drive/1","pid":…,"app_id":…,"title":…,"endpoint":"unix:/…","token":"<64 hex>","headless":true,"started":"…"}`. It is removed on exit.
- **Token.** 32 random bytes, hex. The first message must be `hello` with it, compared in constant time. A wrong token closes the connection and is logged; the third wrong token stops the server. One client at a time: a second gets `busy`.
- **Not checked:** the peer's user id on a Unix socket (the standard library has no stable call for it and Lintel denies `unsafe`); the folder and socket modes are what keep other users out.

## The protocol, `lintel-drive/1`

One JSON object per line, JSON-RPC shaped: `{"id", "method", "params"}` in; `{"id", "result"}` or `{"id", "error": {"code", "message", "data"}}` out. A request is at most 1 MiB and a response at most 64 MiB. The error codes are `unauthorised`, `busy`, `bad_request`, `not_found` (with `data.candidates`), `ambiguous` (with `data.matches`), `disabled`, `timeout`, `no_window`, `too_large` and `quitting`. An unknown method or field is a `bad_request`.

Every request runs on the UI thread between frames; the server thread only parses and forwards.

| Method | Does |
| --- | --- |
| `hello` `{token, client}` | The first message. Returns the protocol, app, pid, headless flag and windows. |
| `windows` | `[{window, kind, title, width, height, scale, focused, modal, rtl}]`; the main window is 1. |
| `tree` `{window?, root?, depth?, format?}` | The tree as text (the default) or JSON nodes. |
| `find` `{selector, all?}` | Matching nodes. |
| `node_at` `{x, y}` | The topmost node at a point. |
| `focus` | The node with the keyboard focus. |
| `act` | Pointer and semantic actions (below). Returns `{settled, frame}`. |
| `keys` | `type`, `press`, `down`, `up`, `commit` (below). |
| `screenshot` `{window?, region?, scale?, max_width?, include_popups?}` | `{width, height, png_base64}`. |
| `wait_for` `{condition, timeout_ms}` | `{met, elapsed_ms, node?}`. |
| `logs` `{since?, level?, contains?, limit?}` | `{lines, next}`. |
| `stats` `{window?, reset?}` | Counters, frame timings, `wants_frame`, `pending_messages`. |
| `set` | Size, scale (headless only), theme, reduced motion, window focus. |
| `query` `{query}` | Select, project, check (below). |
| `batch` `{steps, …}` | Typed steps (below). |
| `actions` | The actions the app registered: `[{name, kind, about, schema}]`. |
| `call` `{name, params}` | Runs one; returns its result with `settled` and `frame`. |
| `bye` `{quit?}` | Ends the session, and the app with `quit`. |

### Selectors and the tree

A node is AccessKit's, converted: `id` (the widget id; stable while the widget keeps its place, not across releases), `path`, `role` (the AccessKit role name), `name`, `value`, `numeric`, `toggled`, `level`, `disabled`, `focused`, `visible`, `expanded`, `live`, `actions`, `bounds` (logical pixels; `x`, `y`, `w`, `h`), `children`, `parent` and `landmark`.

A **path** is the chain from the window down, joined with `/`: a landmark's name (`content`, `sidebar`, `banner`, `status`, `aside`, `search`, `region`), otherwise the role and the quoted name (`Button "Use"`) or the bare role; siblings with the same segment get an index (`ListItem "Dawn"[1]`). Names are cut at 48 characters, `"` becomes `'` and `/` becomes `∕`. The same screen gives the same paths on every run and every OS.

**Visible** means the box has area, is not hidden, and lies inside the window and inside every ancestor that clips its children (a scroll view and a list say so with AccessKit's `clips_children`).

A **selector** has any of `id`, `path`, `role`, `name`, `value`, `level`, `state` (`disabled`, `toggled`, `focused`, `expanded`, `visible`), `landmark` (`content` or `main`, `sidebar` or `navigation`, `banner`, `status` or `contentinfo`, `aside` or `complementary`, `search`, `region`), `within` (a selector an ancestor must match), `nth` (the n-th match in tree order), `window`, and `match` (`exact`, `contains`, `prefix`, `suffix`, `glob` with `*` and `?`) for how `name`, `path` and `value` are read. Matching is case-sensitive; there are no regular expressions.

### Actions and keys

`act` takes `action` (`click`, `double_click`, `right_click`, `middle_click`, `hover`, `leave`, `press`, `release`, `scroll`, `drag`, `focus`, `invoke`, `set_value`) and a `target`: a selector, resolved to the middle of the node's box (it must be exactly one visible node), or a point `{x, y}`. `click` on a disabled node is `disabled` unless `force` is set. `scroll` takes `dx` and `dy`; `drag` takes `to` and `steps`; `modifiers` (`ctrl`, `shift`, `alt`, `super`) are held for the action. `focus`, `invoke` and `set_value` are AccessKit's `Focus`, `Click` and `SetValue`, with no pointer path.

`keys` takes `action` and Lintel's key names: `Enter`, `Tab`, `Escape`, `Space`, `Backspace`, `Delete`, the arrows, `Home`, `End`, `PageUp`, `PageDown`, `Alt`, `Shift`, `Control`, `Super`, `F1` to `F24`, or one character. `type` sends one typed key press per character; `commit` sends text as an input method does; `target` focuses a node first; `repeat` repeats.

Every mutating call settles: it pumps the app and returns `settled: true` once nothing is queued and no animation wants a frame, or `false` after 250 ms. Work running on another thread is not visible until it posts its result, so to wait for a build, use `wait_for` on a node, text or log line.

### Queries and checks

A query is JSON: `{"select": Selector, "fields": […], "sort": "tree"|"reading", "limit": 100, "expect": […]}`. It returns `{nodes, count, checks, ok}`. `reading` sorts top to bottom, then start to end (right to left in a right-to-left window); tops within half a pixel share a row. Checks see every match (up to 2,000), not just the first `limit`.

A check is one object with one check key and its options. Each returns `{check, ok, detail, offenders}`, `offenders` being paths.

| Check | Passes when |
| --- | --- |
| `{"count": {"eq"\|"min"\|"max": n}}` | the number of matches is in range |
| `{"exists": true}`, `{"absent": true}` | at least one, or none, matched |
| `{"all": {…}}`, `{"any": {…}}` | every, or one, match has the state: `enabled`, `disabled`, `visible`, `focused`, `toggled` |
| `{"equal": "width"\|"height"\|"size", "tolerance": 0.5, "per_row": false}` | every match is as wide or tall as the first (of its visual row with `per_row`, for a wrapping grid) |
| `{"aligned": "top"\|"bottom"\|"left"\|"right"\|"centre_x"\|"centre_y", "tolerance", "per_row"}` | edges line up |
| `{"spacing": "horizontal"\|"vertical", "gap": {"equal": true, "min", "max"}}` | gaps between neighbours are equal or in range |
| `{"no_overlap": true}` | no two matches share area |
| `{"inside": Selector}` | every match lies within the first node the selector finds |
| `{"min_size": {"w", "h"}}` | every match is at least that big |
| `{"text": {"field": "name"\|"value", "equals"\|"contains"\|"prefix"\|"matches", "match"}}` | every match's text satisfies it |
| `{"named": true}` | no focusable match lacks a name |
| `{"focus_order": [paths]}` | Tab visits these nodes in this order |

Tolerance is in logical pixels and 0.5 unless set. For example, every card in each row of a grid is as tall as its neighbours, and the footers line up:

```json
{"method": "query", "params": {"query": {
	"select": {"role": "Group"}, "sort": "reading",
	"expect": [{"count": {"min": 2}}, {"equal": "height", "per_row": true}, {"aligned": "top", "per_row": true}, {"no_overlap": true}, {"all": {"visible": true}}]}}}
```

### Batches

`batch` takes `steps` and runs them in order on the UI thread, settling after each mutating step, and stops at the first failure (unless `stop_on_failure` is false). A step is one of `act`, `keys`, `call` (an app action, with an optional `as`), `wait_for`, `query` (with an optional `as` name), `assert` (a query that fails unless every check passes), `screenshot` (`name`, optional `target` node or `region`, `scale`, `max_width`), `set`, `for_each` and `repeat`.

`for_each` runs `do` once for each match of its `query`, binding the match to `$as` in any `target` or `to`; `repeat` runs `do` `times` times. They are the only control flow and bounded: no variables beyond the current item, no arithmetic. A screenshot name may use `{index}` (the iteration), `{name}` (the current item's name) and `{step}`.

`shots` is `named` (the default: the `screenshot` steps and the failure), `each`, `on_failure` or `none`. `shots_dir` writes the PNGs under the temporary folder (or `LINTEL_DRIVE_SHOTS_ROOT`) and returns paths instead of data. On a failure the batch returns a picture of the window and its tree as text. Limits: 500 steps after expansion, 50 screenshots and 50 iterations of a loop, 60 s unless `timeout_ms` says otherwise (at most 10 minutes).

```json
{"method": "batch", "params": {"shots": "named", "steps": [
	{"for_each": {"query": {"select": {"role": "ListItem", "within": {"role": "List", "name": "Pages"}}}, "as": "page", "do": [
		{"act": {"action": "click", "target": "$page"}},
		{"assert": {"query": {"select": {"role": "Heading", "level": 1}, "expect": [{"count": {"eq": 1}}]}}},
		{"screenshot": {"name": "page-{index}-{name}"}}]}}]}}
```

### Screenshots

A screenshot is the window's display list (with the theme's ground and, if asked, the popups) drawn again on the CPU backend in its golden mode: exact, the same bytes as the goldens at that scale, and independent of the GPU or the window. `scale` is 1 or 2; `region` crops (a box or a node) in logical pixels; `max_width` shrinks. The picture is at most 8,192 pixels on a side. It does not show what the compositor adds (the shadow, the real chrome) or what the presenter draws, and Wayland compositors may place a popup elsewhere than the picture does.

### Waiting

`wait_for` conditions: `{"node": Selector, "state": "present"|"absent"|"enabled"|"focused"}`, `{"text": "…", "in": "tree"|"live"|"logs"}`, `{"settled": true, "quiet_ms": 200}`, `{"frame_after": n}`, `{"stamp_at_least": n}`, `{"log": {"contains", "level"}}`. The server holds the reply and pumps the app while it waits (at most 120 s); the UI does not draw during that time. A `text` condition in `logs` and a `log` condition only see lines written after the wait began.

### Frame stamps

An app can number the state its view shows by implementing `App::frame_stamp` (0 by default). Each recorded frame carries `stamp` (the app's number for the model that frame was built from) and `t_us` (microseconds on the frame log's clock when the frame was presented). `{"stamp_at_least": n}` is met by the first kept frame whose stamp is at least `n` and replies with it as `frame_record`; the frames of every window count. An in-process test reads `lintel_drive::log::now_us()` when it sends a value, then `wait_for` (or `log::frames_since(frame)`) gives the frame, and `t_us` minus the time sent is input to pixels.

```json
{"method": "wait_for", "params": {"condition": {"stamp_at_least": 7}, "timeout_ms": 1000}}
{"met": true, "elapsed_ms": 0, "node": null, "frame_record": {"frame": 12, "window": 1, "total_us": 38, "view_us": 0, "layout_us": 0, "paint_us": 38, "present_us": 0, "stamp": 7, "t_us": 128406}}
```

Where frames come from: the windowed shell records one after each present (`t_us` is read right after the present call returns); the headless runner builds and records a frame for a window whose view changed, between events and while a request waits (a headless run has no surface, so there is no present); the harness records one on each idle paint of `wait_for` and `settled`, and with `HarnessBuilder::render_frames(true)` first renders it on the CPU backend in its fast mode, which shows as `present_us`. A real window is not drawn while a request waits, so a `wait_for` there sees frames from before and after, not during. Without the `drive` feature nothing is recorded and `frame_stamp` is never called.

## App-registered actions

The equivalent of Tauri commands, and the only way to reach app state that is not on screen. The app opts in per action; Lintel exposes nothing by default, and an app that registers none lists none.

```rust
let mut actions = DriveActions::new();
actions
	.query("model.summary", "What the model holds.", Schema::empty_object(),
		|app: &MyApp, _: Value| Ok(json!({"screen": app.screen().word()})))       // sees &A only
	.command("screen.go", "Show a screen.", Schema::parse(SCREEN_SCHEMA)?,
		|params: Value| Screen::from_word(&params["screen"]).map(Msg::Go).ok_or("…")); // becomes one Msg
// behind `#[cfg(feature = "drive")]`
ShellOptions { drive: Some(Box::new(actions)), .. }
```

- A **query** gets `&A` and returns JSON: read-only by the type system.
- A **command** only turns typed parameters into one of the app's own messages, which then go through `update` like a click and settle. It cannot reach past the app's message set, so the app's own rules still hold.
- Parameters are described by a hand-written JSON Schema in a small subset (`type`, `enum`, `required`, `properties`, `items`, `minimum`, `maximum`, `maxLength`, and the notes `description`, `title`, `default`). `Schema::parse` refuses any other keyword at registration, and arguments are checked before the function runs: a bad call fails with the path of the mismatch (`$.page: "x" is not one of …`) and never reaches the app. An object that lists `properties` accepts no others.
- Actions run against the main window's runtime (`Host::as_any_mut`, which only a plain `Runtime` answers).
- In a test: `Harness::with_actions(registry)` makes `actions` and `call` work in-process.

## From a test

`impl DriveTarget for Harness` means the same JSON runs in a test, on the frozen clock, with no socket and no thread:

```rust
let result = ui.drive(json!({"method": "query", "params": {"query": {
	"select": {"role": "Group"}, "expect": [{"equal": "height", "per_row": true}]}}}))?;
assert_eq!(result["ok"], true);
```

`crates/lintel-test/tests/cards.rs` checks the card grid this way, and `crates/lintel-test/tests/drive.rs` covers every method against a small app. The harness reads its tree at scale 1 and refuses a `set` of another scale; a screenshot takes its own scale.

`apps/gallery/tests/drive_headless.rs` starts the gallery headless with no display variables and drives it over its socket: `cargo test -p lintel-gallery --features drive --test drive_headless`.

## The rings

`lintel_drive::log::push(level, source, text)` writes to a bounded ring of 2,000 lines that `logs` reads (the shell's own log lines go in when the feature is on); frames are recorded with their timings, stamp and time (600 kept) for `stats` and `wait_for`. Nothing is written to disk. An app's own log lines belong in the ring only if the app puts them there.

## Not here yet

- Recorded drive scripts with `expect_png` and `expect_a11y`, and the CI jobs (live smoke test, xvfb, macOS, Windows).
- A task count in core, so `settled` could include background work.
- A real window's own frame as a screenshot source (`source: "presented"`).

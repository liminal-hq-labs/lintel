# The MCP server, `lintel-mcp`

`lintel-mcp` is a stdio [Model Context Protocol](https://modelcontextprotocol.io) server (version 2025-06-18, tools only) that launches a Lintel app, or attaches to one the owner started, and drives it over the [drive protocol](drive.md). It is a separate binary with `serde_json` as its only dependency: no async runtime, no Lintel crate, so it builds in seconds and speaks the protocol and nothing else. Decisions UIK-250 and UIK-251.

```text
agent ──stdio MCP──▶ lintel-mcp ──Unix socket + token──▶ the app (feature `drive`, LINTEL_DRIVE=1)
                        │ spawns it (own process group), keeps its stdout and stderr in two 4,000-line rings
```

## Registering it

An app repository checks in a `.mcp.json` at its root. Lintel is a local path (it has no remote), so the command names the binary built from a clone beside the repository:

```json
{
	"mcpServers": {
		"lintel": {
			"command": "/home/you/source/liminal-hq-labs/lintel/target/debug/lintel-mcp",
			"env": {"LINTEL_MCP_ROOTS": "/home/you/source:/mnt/scratch/target"}
		}
	}
}
```

Build it with `cargo build -p lintel-mcp` in Lintel (`--release` is 737 KiB, with no async runtime). Then `lintel_session` with `action: "start"` and `command` set to the app's dev binary.

## The tools

Each tool maps onto one drive method. Selectors, checks and steps are the drive protocol's (`docs/drive.md`).

| Tool | Does |
| --- | --- |
| `lintel_session` | `start`, `attach`, `list`, `status`, `stop` |
| `lintel_screenshot` | a picture of a window, node or region (an image, or saved to `file_path`) |
| `lintel_tree`, `lintel_find`, `lintel_node_at` | read the accessibility tree |
| `lintel_interact`, `lintel_keyboard` | pointer, semantic and keyboard input |
| `lintel_wait_for` | wait in the app for a node, text, log line or frame |
| `lintel_query` | select nodes and check layout and state (equal sizes, alignment, overlap, names) |
| `lintel_batch` | typed steps in one call, with pictures; `shots_dir` writes them to files |
| `lintel_list_actions`, `lintel_call_action` | the actions the app registered (`docs/drive.md`, App-registered actions) |
| `lintel_read_logs`, `lintel_stats`, `lintel_windows`, `lintel_set` | the app's log ring and the process output, frame counters, windows, size and theme |
| `lintel_record` | record this session's input calls as a drive script (a JSON array of requests) |

A screenshot comes back as MCP image content. A failed check is data in a successful result (`ok: false` with offenders); a failed request is an error result with the protocol's code (`not_found` lists the nearest names).

## Starting an app

`lintel_session {"action": "start", "command": "…", "args": […]}` runs the app **headless** (`LINTEL_HEADLESS=1`, no window at all). `"display": "xvfb"` runs the real window shell on a private X server made by `xvfb-run` (`size` is the screen, `scale` 1 or 2), which exercises everything the headless runner cannot: the winit event loop, presentation, popups as the shell makes them. Both are for a machine whose owner must not see a window.

**The launcher keeps off the desktop.** The app's environment is built from scratch: `DISPLAY`, `WAYLAND_DISPLAY`, `WAYLAND_SOCKET`, `DBUS_SESSION_BUS_ADDRESS` and `XAUTHORITY` are dropped, `XDG_SESSION_TYPE` is `x11`, and `XDG_RUNTIME_DIR`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME` and `XDG_CACHE_HOME` are folders private to the session under the temporary folder (so the app's settings, recent files and drive socket are not the owner's, and the socket has nobody to clash with). Only `xvfb` brings a display back, and only the one `xvfb-run` made. The server sets `LINTEL_DRIVE=1`, `LINTEL_HEADLESS=1` (headless), `LINTEL_HEADLESS_SCALE`, `LINTEL_CLIPBOARD` and `WINIT_X11_SCALE_FACTOR` itself; a caller's `env` cannot set them, the display variables or the XDG folders, and the app's inherited `LINTEL_*` variables are dropped. `LINTEL_RENDERER` defaults to `auto`.

**Roots.** `command` and `cwd` must resolve (symbolic links followed) under `LINTEL_MCP_ROOTS` (a path list, default `~/source`). Files the server writes (`file_path`, `shots_dir`, recorded scripts) must be absolute and under those roots, the temporary folder or `LINTEL_MCP_OUT` (default `~/Documents/Liminal HQ`); `..` is refused.

**Lifetime.** The app runs in its own process group. `stop` asks it to quit (`bye`), then ends the group (so `xvfb-run`'s Xvfb goes with it) and removes the private folders. When the server's input closes, the same happens. A server that is killed outright cannot clean up: end its app's group by hand.

## Attaching

An app the owner started with `LINTEL_DRIVE=1` (a drive build; it prints `lintel-drive: listening on …`) is found through its session file: `lintel_session {"action": "list"}` shows the running apps (never their tokens), `attach` connects to the only one, or to `pid`, or to an explicit `endpoint` and `token`. `stop` detaches and leaves the app running. Input is injected at Lintel's event boundary, never to X11 or Wayland, so the owner's pointer and focus do not move; the title bar says "— driven" while it is on.

## Checks it has

`crates/lintel-mcp/tests/protocol.rs` covers the handshake, the tool names, a refusal outside the roots, the refusal to override the drive variables and the environment a launched app gets (read back from a stand-in that prints it, run with the server itself holding a display). `crates/lintel-mcp/tests/gallery.rs` drives the gallery through `tools/call` end to end: headless, on a private Xvfb display with the real winit window, attached to an app started by hand, and the app ending when the server's input closes. It builds the gallery with the drive feature first, so run it with no display variables: `env -u DISPLAY -u WAYLAND_DISPLAY XDG_SESSION_TYPE=x11 cargo test -p lintel-mcp`.

## Not here

Windows and macOS process handling (the group kill uses `kill` on Unix; elsewhere only the child is ended), a client-side timeout that keeps the connection after a stuck call (a timeout ends the session), `include_bounds` for the text tree, and the `source: "presented"` screenshot.

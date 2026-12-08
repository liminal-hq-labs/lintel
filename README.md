# Lintel

<p align="center"><img src="assets/hero.svg" alt="Lintel — a Rust UI toolkit for Liminal HQ apps" width="100%"></p>

<p align="center">
  <img src="https://img.shields.io/badge/status-experimental-e89930" alt="Status: experimental">
  <img src="https://img.shields.io/badge/licence-Apache--2.0%20OR%20MIT-3fb950" alt="Licence: Apache-2.0 OR MIT">
</p>

A Rust UI toolkit for Liminal HQ apps: a retained widget tree, the Afterglow look, our own title bar and menus, and the same pixels on Linux and Windows. The first app built on it is the ReactOS remix builder.

> **Status:** experimental and local only. The workspace, the design tokens and the message catalogue exist. Every other crate is a stub that registers the modules the work packages will fill, and the gallery prints its version. There is no remote and nothing is published.

## What it's for

- A small native app in the Liminal HQ style, with the shared chrome (a 40 px title bar with GNOME-style round buttons, an app menu and a menu bar) instead of a web view.
- Pixel-identical test output: CPU goldens are byte-identical on every machine, and the GPU backend is checked against them.
- Right-to-left and long-text locales that work from the first screen, with every string typed through a message catalogue.
- A screen-reader tree for every window, through AT-SPI on Linux and UI Automation on Windows.

## Crates

| Crate | What it holds |
| --- | --- |
| `lintel-tokens` | Design tokens: themes, roles, spacing, radius, type, shadows and motion |
| `lintel-i18n` | Message catalogue with compile-time keys, plurals and pseudo-locales |
| `lintel-scene` | The display list both renderers draw |
| `lintel-text` | Shaping, bidi, caret geometry and the bundled fonts |
| `lintel-core` | Widget tree, app loop, events, focus, layout and the accessibility tree |
| `lintel-render` | The CPU backend (vello_cpu) and the GPU backend (vello on wgpu) |
| `lintel-widgets` | Widgets and window chrome, one module per widget |
| `lintel-shell` | Windows, input, clipboard and system appearance, for Linux and Windows |
| `lintel-test` | Headless harness: scripted input, PNG and accessibility goldens, GPU parity |
| `lintel-drive` | An opt-in, local-only remote control: tree, queries, batches, screenshots and app-registered actions |
| `lintel-mcp` | A stdio MCP server that launches or attaches to an app and drives it |
| `apps/gallery` | Every widget in every theme and locale |

## Build and run

```sh
cargo run -p lintel-gallery        # prints the gallery's version for now
cargo build -p lintel-gallery --no-default-features   # CPU-only build
make validate                      # the local gate
```

## Documentation

- [SPEC.md](SPEC.md) — behaviour and interfaces
- [docs/decisions.md](docs/decisions.md) — decisions and why
- [docs/progress.md](docs/progress.md) — phase log
- [docs/work-packages.md](docs/work-packages.md) — the work packages and who owns what
- [docs/architecture.md](docs/architecture.md), [docs/window-chrome.md](docs/window-chrome.md), [docs/theming.md](docs/theming.md), [docs/i18n.md](docs/i18n.md), [docs/accessibility.md](docs/accessibility.md) and [docs/testing.md](docs/testing.md)
- [AGENTS.md](AGENTS.md) — contributor and agent rules

## Part of Liminal HQ Labs

Lintel is a [Liminal HQ Labs](https://github.com/liminal-hq-labs) experiment. Experiments from Liminal HQ — early, rough and open. If it proves itself, it [graduates](https://github.com/liminal-hq-labs/.github/blob/main/docs/labs-charter.md#graduation) to [Liminal HQ](https://github.com/liminal-hq).

## Licence

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT licence](LICENSE-MIT), at your option. Bundled fonts are under the SIL Open Font Licence 1.1, with their licence texts alongside.
